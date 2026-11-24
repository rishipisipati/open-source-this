// Web Audio plumbing for a call: mic capture (AudioWorklet -> PCM16 16 kHz frames), agent playback
// (PCM16 24 kHz chunks on a scheduler with a jitter buffer and barge-in drop), and level metering.
// No VAD or turn-taking here: the server decides states; levels only drive the Vessel.
import { OUT_RATE, type AudioHeader } from './protocol';

const WORKLET_URL = `${import.meta.env.BASE_URL}audio/capture-worklet.js`;
const JITTER_S = 0.1; // ~100 ms initial jitter buffer (ws-protocol.md section 2)
const NOISE_FLOOR = 0.02;

/** RMS of an analyser's current window, normalized to 0..1 with a noise floor and a soft knee. */
export function meter(an: AnalyserNode, buf: Float32Array<ArrayBuffer>): number {
  an.getFloatTimeDomainData(buf);
  let sum = 0;
  for (let i = 0; i < buf.length; i++) {
    const v = buf[i] ?? 0;
    sum += v * v;
  }
  const rms = Math.sqrt(sum / buf.length);
  const over = Math.max(0, rms - NOISE_FLOOR);
  return 1 - Math.exp(-over * 8);
}

export class MicDeniedError extends Error {}
export class MicUnavailableError extends Error {}

/** Microphone capture. Open with Mic.open(ctx); frames arrive on onFrame while not paused. */
export class Mic {
  onFrame: (pcm: ArrayBuffer) => void = () => {};
  private buf = new Float32Array(1024);
  private constructor(
    private stream: MediaStream,
    private src: MediaStreamAudioSourceNode,
    private node: AudioWorkletNode,
    private sink: GainNode,
    private analyser: AnalyserNode,
  ) {
    node.port.onmessage = (e: MessageEvent<ArrayBuffer>) => this.onFrame(e.data);
  }

  /** Ask for the microphone (AEC/NS/AGC on: barge-in depends on echo cancellation). */
  static async request(): Promise<MediaStream> {
    if (!navigator.mediaDevices?.getUserMedia) throw new MicUnavailableError('No microphone API.');
    try {
      return await navigator.mediaDevices.getUserMedia({
        audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
      });
    } catch (e) {
      const name = (e as DOMException)?.name;
      if (name === 'NotAllowedError' || name === 'SecurityError') throw new MicDeniedError('Microphone blocked.');
      throw new MicUnavailableError('No microphone found.');
    }
  }

  static async open(ctx: AudioContext, stream: MediaStream): Promise<Mic> {
    await ctx.audioWorklet.addModule(WORKLET_URL);
    const src = ctx.createMediaStreamSource(stream);
    const node = new AudioWorkletNode(ctx, 'zm-capture', { numberOfInputs: 1, numberOfOutputs: 1, channelCount: 1 });
    const analyser = ctx.createAnalyser();
    analyser.fftSize = 1024;
    // A silent sink keeps the worklet pulled by the graph in every browser.
    const sink = ctx.createGain();
    sink.gain.value = 0;
    src.connect(node);
    src.connect(analyser);
    node.connect(sink).connect(ctx.destination);
    return new Mic(stream, src, node, sink, analyser);
  }

  level(): number {
    return meter(this.analyser, this.buf);
  }

  close() {
    this.onFrame = () => {};
    try {
      this.node.port.postMessage({ type: 'stop' });
      this.node.port.onmessage = null;
      this.src.disconnect();
      this.node.disconnect();
      this.sink.disconnect();
      this.analyser.disconnect();
    } catch {
      /* already disconnected */
    }
    for (const t of this.stream.getTracks()) t.stop();
  }
}

interface Scheduled {
  utterance: number;
  src: AudioBufferSourceNode;
  stopped: boolean;
}

/** Agent audio scheduler. Plays chunks in arrival (= seq) order; drops stale utterances on barge-in. */
export class Player {
  /** Called when a sentence starts playing (for spoken/unspoken captions). */
  onSentence: (utterance: number, sentence: number) => void = () => {};
  /** Called when the last chunk of an utterance finished playing (client sends `played`). */
  onPlayed: (utterance: number) => void = () => {};

  private out: GainNode;
  private analyser: AnalyserNode;
  private buf = new Float32Array(1024);
  private nextTime = 0;
  private lastInterrupted = 0;
  private finished = new Set<number>();
  private expectedSeq = new Map<number, number>();
  private live: Scheduled[] = [];
  private timers = new Map<number, ReturnType<typeof setTimeout>[]>();
  private closed = false;

  constructor(private ctx: AudioContext) {
    this.out = ctx.createGain();
    this.analyser = ctx.createAnalyser();
    this.analyser.fftSize = 1024;
    this.out.connect(this.analyser).connect(ctx.destination);
  }

  /** True if this chunk must be dropped (stale after barge-in, already finished, or a duplicate). */
  isStale(h: AudioHeader): boolean {
    if (h.utterance <= this.lastInterrupted || this.finished.has(h.utterance)) return true;
    return h.seq < (this.expectedSeq.get(h.utterance) ?? 0);
  }

  enqueue(h: AudioHeader, pcm: Int16Array): boolean {
    if (this.closed || this.isStale(h)) return false;
    const u = h.utterance;
    const first = !this.expectedSeq.has(u);
    this.expectedSeq.set(u, h.seq + 1);

    const now = this.ctx.currentTime;
    if (this.nextTime < now + 0.01) this.nextTime = now + JITTER_S;
    const at = this.nextTime;
    const n = Math.max(1, pcm.length);
    const ab = this.ctx.createBuffer(1, n, OUT_RATE);
    const ch = ab.getChannelData(0);
    for (let i = 0; i < pcm.length; i++) ch[i] = (pcm[i] ?? 0) / 0x8000;
    const src = this.ctx.createBufferSource();
    src.buffer = ab;
    src.connect(this.out);
    src.start(at);
    this.nextTime = at + ab.duration;
    const item: Scheduled = { utterance: u, src, stopped: false };
    this.live.push(item);

    if (first || h.sentenceStart) this.later(u, (at - now) * 1000, () => this.onSentence(u, h.sentence));
    src.addEventListener('ended', () => {
      this.live = this.live.filter((x) => x !== item);
      if (item.stopped || this.closed) return;
      if (h.last && u > this.lastInterrupted) {
        this.finished.add(u);
        this.expectedSeq.delete(u);
        this.onPlayed(u);
      }
    });
    return true;
  }

  /** Barge-in: drop every chunk of utterances <= u, now and later. */
  interrupt(u: number) {
    this.lastInterrupted = Math.max(this.lastInterrupted, u);
    for (const item of this.live.filter((x) => x.utterance <= u)) this.kill(item);
    for (const [k, ts] of this.timers) {
      if (k <= u) {
        ts.forEach(clearTimeout);
        this.timers.delete(k);
      }
    }
    if (this.live.length === 0) this.nextTime = 0;
  }

  level(): number {
    return this.live.length ? meter(this.analyser, this.buf) : 0;
  }

  close() {
    this.closed = true;
    for (const item of [...this.live]) this.kill(item);
    for (const ts of this.timers.values()) ts.forEach(clearTimeout);
    this.timers.clear();
    this.finished.clear();
    this.expectedSeq.clear();
    try {
      this.out.disconnect();
      this.analyser.disconnect();
    } catch {
      /* already disconnected */
    }
  }

  private kill(item: Scheduled) {
    item.stopped = true;
    try {
      item.src.stop();
    } catch {
      /* not started */
    }
    item.src.disconnect();
    this.live = this.live.filter((x) => x !== item);
  }

  private later(u: number, ms: number, fn: () => void) {
    const t = setTimeout(fn, Math.max(0, ms));
    const list = this.timers.get(u) ?? [];
    list.push(t);
    this.timers.set(u, list);
  }
}
