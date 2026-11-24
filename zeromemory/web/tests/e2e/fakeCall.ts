// A small typed fake of the call WebSocket (handoff/arch/ws-protocol.md), installed with
// page.routeWebSocket so no server is needed. It speaks enough of the protocol to drive one call:
// states, captions (sim-script lines only), short agent audio, barge-in, and the wipe receipt.
import type { Page, WebSocketRoute } from '@playwright/test';
import { buildAudioFrame, type ClientMessage, type ServerEvent, type WipeReceipt } from '../../src/lib/call/protocol';

export const AGENT_LINE = 'Set it down for the evening. Tomorrow will be exactly as large as it is.';
const SENTENCE_ENDS = [28, AGENT_LINE.length];

export interface FakeCallOptions {
  /** Interrupt the agent when the client barges in (second `say` or `ptt_begin` while speaking). */
  bargeIn?: boolean;
  /** Receipt fields to override. */
  receipt?: Partial<WipeReceipt>;
  /** Number of 40 ms chunks per sentence of the first reply (later replies use 4). */
  chunks?: number;
}

function tone(samples: number, hz: number): Int16Array {
  const out = new Int16Array(samples);
  for (let i = 0; i < samples; i++) out[i] = Math.round(Math.sin((2 * Math.PI * hz * i) / 24000) * 9000);
  return out;
}

export class FakeCall {
  readonly messages: ClientMessage[] = [];
  readonly micFrameSizes: number[] = [];
  ws: WebSocketRoute | null = null;
  url = '';
  closed = false;
  private utterance = 0;
  private speaking: number | null = null;
  private userTurn = 0;
  private timers: ReturnType<typeof setTimeout>[] = [];

  constructor(private opts: FakeCallOptions = {}) {}

  static async install(page: Page, opts: FakeCallOptions = {}): Promise<FakeCall> {
    const fake = new FakeCall(opts);
    await page.routeWebSocket(/\/api\/calls\/ws/, (ws) => fake.attach(ws));
    return fake;
  }

  private attach(ws: WebSocketRoute) {
    // One fake serves consecutive calls: each socket starts from nothing, like the real server.
    this.ws = ws;
    this.closed = false;
    this.utterance = 0;
    this.userTurn = 0;
    this.speaking = null;
    this.url = ws.url();
    ws.onMessage((m) => {
      if (typeof m !== 'string') {
        this.micFrameSizes.push(m.length);
        return;
      }
      const msg = JSON.parse(m) as ClientMessage;
      this.messages.push(msg);
      this.handle(msg);
    });
    ws.onClose(() => {
      this.closed = true;
      this.timers.forEach(clearTimeout);
    });
    this.send({ type: 'state', state: 'connecting', at_ms: 0 });
  }

  send(ev: ServerEvent) {
    if (!this.closed) this.ws?.send(JSON.stringify(ev));
  }

  sendAudio(utterance: number, sentence: number, seq: number, last: boolean, sentenceStart: boolean, samples = tone(960, 220)) {
    if (this.closed) return;
    const buf = buildAudioFrame({ utterance, sentence, seq, last, sentenceStart }, samples);
    this.ws?.send(Buffer.from(buf));
  }

  private later(ms: number, fn: () => void) {
    this.timers.push(setTimeout(fn, ms));
  }

  private handle(msg: ClientMessage) {
    switch (msg.type) {
      case 'start':
        this.send({
          type: 'ready',
          call_id: 'fake-call',
          persona: { id: 1, name: 'Brother Null' },
          mode: 'sim',
          in_rate: 16000,
          out_rate: 24000,
          limits: { idle_ms: 300000, max_call_ms: 3600000, say_max_chars: 500 },
        });
        this.send({ type: 'state', state: 'listening', at_ms: 5 });
        this.send({ type: 'resident', audio_bytes: 0, context_bytes: 512, context_tokens: 40, context_cap_tokens: 4096, turns: 0 });
        break;
      case 'say':
      case 'ptt_begin':
        if (this.speaking != null && this.opts.bargeIn) {
          this.interrupt();
          if (msg.type === 'ptt_begin') break;
        }
        if (msg.type === 'say') this.reply(msg.text);
        break;
      case 'played':
        if (msg.utterance_id === this.speaking) {
          this.speaking = null;
          this.send({ type: 'state', state: 'listening', at_ms: 900 });
        }
        break;
      case 'hangup':
        this.wipe();
        break;
      default:
        break;
    }
  }

  private reply(text: string) {
    const u = ++this.utterance;
    const user = ++this.userTurn;
    this.send({ type: 'state', state: 'thinking', at_ms: 100 });
    this.send({ type: 'caption', role: 'user', utterance_id: user, text, final: true });
    this.send({ type: 'caption', role: 'agent', utterance_id: u, text: AGENT_LINE.slice(0, SENTENCE_ENDS[0]), final: false, sentence_ends: [SENTENCE_ENDS[0]!] });
    this.later(120, () => {
      this.speaking = u;
      this.send({ type: 'state', state: 'speaking', at_ms: 300, utterance_id: u });
      this.send({ type: 'metrics', turn: user, eos_to_first_audio_ms: 840, stt_ms: 120, llm_first_sentence_ms: 300, tts_first_chunk_ms: 180 });
      this.send({ type: 'caption', role: 'agent', utterance_id: u, text: AGENT_LINE, final: true, sentence_ends: SENTENCE_ENDS });
      this.send({ type: 'resident', audio_bytes: 38400, context_bytes: 2048, context_tokens: 120, context_cap_tokens: 4096, turns: user });
      const n = u === 1 ? (this.opts.chunks ?? 4) : 4;
      let seq = 0;
      for (let s = 0; s < 2; s++) {
        for (let i = 0; i < n; i++) {
          const mySeq = seq++;
          const last = s === 1 && i === n - 1;
          this.later(mySeq * 10, () => {
            if (this.speaking === u) this.sendAudio(u, s, mySeq, last, i === 0);
          });
        }
      }
    });
  }

  private interrupt() {
    const u = this.speaking;
    if (u == null) return;
    this.speaking = null;
    this.send({ type: 'state', state: 'interrupted', at_ms: 500, utterance_id: u });
    this.send({ type: 'caption', role: 'agent', utterance_id: u, text: AGENT_LINE.slice(0, SENTENCE_ENDS[0]), final: true, sentence_ends: [SENTENCE_ENDS[0]!], interrupted: true });
    // A late chunk of the interrupted utterance (marked last): the client must drop it, never `played` it.
    this.sendAudio(u, 1, 99, true, false);
    this.send({ type: 'state', state: 'listening', at_ms: 520 });
  }

  private wipe() {
    this.send({ type: 'state', state: 'wiping', at_ms: 1000 });
    this.later(50, () => {
      this.send({
        type: 'wiped',
        reason: 'hangup',
        duration_ms: 278000,
        turns: this.userTurn,
        audio_bytes_zeroed: 3355443,
        context_tokens_dropped: 812,
        model_cache: 'unloaded',
        ...this.opts.receipt,
      });
      this.ws?.close({ code: 1000, reason: 'bye' });
      this.closed = true;
    });
  }

  /** Drop the connection without a receipt (network loss). */
  drop() {
    this.ws?.close({ code: 1011, reason: '' });
    this.closed = true;
  }

  played(u: number): boolean {
    return this.messages.some((m) => m.type === 'played' && m.utterance_id === u);
  }
}
