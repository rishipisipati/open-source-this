// One call: ticket (POST) -> WebSocket -> mic + playback -> wipe receipt. Implements ws-protocol.md.
// Everything said lives only in this object's fields while the call is open and is cleared at wipe
// start. Nothing is persisted, logged or sent anywhere but the call socket.
import { api, ApiError, unwrap } from '../api/client';
import { problemSlug, type Persona } from '../api/types';
import { Mic, MicDeniedError, MicUnavailableError, Player } from './audio';
import {
  parseAudioFrame,
  parseEvent,
  wsUrl,
  type CaptionEvent,
  type ClientMessage,
  type ReadyEvent,
  type ResidentEvent,
  type ServerEvent,
  type ServerState,
  type WipeReceipt,
} from './protocol';

export type Phase = 'idle' | 'connecting' | 'active' | 'ending' | 'absolution';
export type VesselState = 'idle' | ServerState;
export type CallErrorKind = 'mic-denied' | 'mic-missing' | 'unreachable' | 'engine' | 'call-active' | 'at-capacity' | 'gone';
export interface CallError {
  kind: CallErrorKind;
  /** Fixed server copy for engine errors (never content). */
  detail?: string;
}
export interface Caption {
  role: 'user' | 'agent';
  id: number;
  text: string;
  final: boolean;
  sentenceEnds?: number[];
  interrupted?: boolean;
}
/** How the call ended, for the Absolution moment. */
export interface Ending {
  personaName: string;
  receipt: WipeReceipt | null;
  variant: 'receipt' | 'network' | 'missing';
}

const API_BASE = (import.meta.env.VITE_API_BASE ?? '').replace(/\/$/, '');
const RECEIPT_WAIT_MS = 3000;
const INTERRUPTED_HOLD_MS = 500;
const SAY_GAP_MS = 1000;

export class CallSession {
  phase = $state<Phase>('idle');
  /** Visual state for the Vessel (server state, with the 500 ms "interrupted" hold). */
  vessel = $state<VesselState>('idle');
  persona = $state<Pick<Persona, 'id' | 'name'> | null>(null);
  ready = $state<ReadyEvent | null>(null);
  startedAt = $state<number | null>(null);
  muted = $state(false);
  talking = $state(false);
  captions = $state<Caption[]>([]);
  /** utterance id -> sentence index playing; Infinity once fully played. */
  progress = $state<Record<number, number>>({});
  /** Bumps once per agent turn (polite "New reply" announcement). */
  replies = $state(0);
  latencyMs = $state<number | null>(null);
  resident = $state<ResidentEvent | null>(null);
  error = $state<CallError | null>(null);
  ending = $state<Ending | null>(null);
  /** Last non-fatal server error (fixed copy, e.g. rate_limited); cleared on the next turn. */
  notice = $state<string | null>(null);
  lastSayAt = 0;

  private ctx: AudioContext | null = null;
  private mic: Mic | null = null;
  private player: Player | null = null;
  private ws: WebSocket | null = null;
  private gen = 0;
  private receiptTimer: ReturnType<typeof setTimeout> | undefined;
  private holdUntil = 0;
  private holdTimer: ReturnType<typeof setTimeout> | undefined;
  private pendingState: VesselState | null = null;
  private gotReceipt = false;

  get active(): boolean {
    return this.phase === 'connecting' || this.phase === 'active' || this.phase === 'ending';
  }

  /** Start a call. Must be called from a user gesture (creates the AudioContext). */
  async start(p: Pick<Persona, 'id' | 'name'>): Promise<void> {
    if (this.active) return;
    const my = ++this.gen;
    this.resetCallState();
    this.persona = { id: p.id, name: p.name };
    this.error = null;
    this.ending = null;
    this.phase = 'connecting';
    this.vessel = 'connecting';
    const ctx = new AudioContext({ latencyHint: 'interactive' });
    this.ctx = ctx;
    void ctx.resume().catch(() => {});
    try {
      const stream = await Mic.request();
      if (my !== this.gen) {
        stream.getTracks().forEach((t) => t.stop());
        return;
      }
      let mic: Mic;
      try {
        mic = await Mic.open(ctx, stream);
      } catch (e) {
        stream.getTracks().forEach((t) => t.stop()); // never leave the microphone hot
        throw e;
      }
      if (my !== this.gen) {
        mic.close();
        return;
      }
      this.mic = mic;
      const ticket = await unwrap(api.POST('/api/calls/tickets', { body: { persona_id: p.id } }));
      if (my !== this.gen) return;
      this.player = new Player(ctx);
      this.player.onSentence = (u, s) => {
        if ((this.progress[u] ?? -1) !== Infinity) this.progress = { ...this.progress, [u]: s };
      };
      this.player.onPlayed = (u) => {
        this.progress = { ...this.progress, [u]: Infinity };
        this.send({ type: 'played', utterance_id: u });
      };
      this.mic.onFrame = (pcm) => {
        if (!this.muted && this.ws?.readyState === WebSocket.OPEN && this.phase === 'active') this.ws.send(pcm);
      };
      this.open(wsUrl(ticket.ws_path, API_BASE, location.origin), my);
    } catch (e) {
      if (my !== this.gen) return;
      this.fail(this.classify(e));
    }
  }

  private open(url: string, my: number) {
    const ws = new WebSocket(url);
    ws.binaryType = 'arraybuffer';
    this.ws = ws;
    let opened = false;
    ws.onopen = () => {
      opened = true;
      this.send({ type: 'start', protocol: 1, turn_mode: 'auto' });
    };
    ws.onmessage = (m: MessageEvent<ArrayBuffer | string>) => {
      if (my !== this.gen) return;
      if (typeof m.data === 'string') {
        const ev = parseEvent(m.data);
        if (ev) this.onEvent(ev);
      } else {
        const f = parseAudioFrame(m.data);
        if (f && this.phase === 'active') this.player?.enqueue(f.header, f.samples);
      }
    };
    ws.onclose = () => {
      if (my !== this.gen || this.ws !== ws) return;
      this.ws = null;
      if (this.gotReceipt) return;
      if (!opened && this.phase === 'connecting') {
        this.fail({ kind: 'unreachable' });
      } else if (this.phase === 'connecting' || this.phase === 'active') {
        this.finish({ variant: 'network', receipt: null });
      } else if (this.phase === 'ending') {
        this.finish({ variant: 'missing', receipt: null });
      }
    };
  }

  private onEvent(ev: ServerEvent) {
    switch (ev.type) {
      case 'ready':
        this.ready = ev;
        this.phase = 'active';
        this.startedAt = Date.now();
        break;
      case 'state':
        this.onState(ev.state, ev.utterance_id);
        break;
      case 'caption':
        this.onCaption(ev);
        break;
      case 'metrics':
        this.latencyMs = ev.eos_to_first_audio_ms;
        break;
      case 'resident':
        this.resident = ev;
        break;
      case 'error':
        if (ev.fatal) {
          // The server still wipes and sends the receipt (engine_failure); remember why.
          this.error = { kind: 'engine', detail: ev.message };
        } else {
          this.notice = ev.message;
        }
        break;
      case 'wiped':
        this.gotReceipt = true;
        this.finish({ variant: 'receipt', receipt: ev });
        break;
      case 'vad':
        break;
    }
  }

  private onState(s: ServerState, u?: number) {
    if (s === 'thinking') this.notice = null;
    if (s === 'interrupted') {
      if (u != null) this.player?.interrupt(u);
      this.setVessel('interrupted');
      this.holdUntil = Date.now() + INTERRUPTED_HOLD_MS;
      return;
    }
    if (s === 'wiping') {
      this.beginWipe();
      return;
    }
    if (this.phase === 'ending') return;
    const wait = this.holdUntil - Date.now();
    if (wait > 0) {
      this.pendingState = s;
      clearTimeout(this.holdTimer);
      this.holdTimer = setTimeout(() => {
        if (this.pendingState && this.phase === 'active') this.setVessel(this.pendingState);
        this.pendingState = null;
      }, wait);
      return;
    }
    this.setVessel(s);
  }

  private setVessel(s: VesselState) {
    this.vessel = s;
  }

  private onCaption(ev: CaptionEvent) {
    if (this.phase !== 'active') return;
    const i = this.captions.findIndex((c) => c.role === ev.role && c.id === ev.utterance_id);
    const c: Caption = {
      role: ev.role,
      id: ev.utterance_id,
      text: ev.text,
      final: ev.final,
      sentenceEnds: ev.sentence_ends,
      interrupted: ev.interrupted,
    };
    if (i >= 0) {
      this.captions[i] = c;
    } else {
      if (ev.role === 'agent') this.replies++;
      // Keep only the recent exchange on screen: older lines are dropped from RAM too.
      this.captions = [...this.captions, c].slice(-6);
    }
  }

  /** Wipe start: captions are cleared now, not at the end (spec 4, client duties). */
  private beginWipe() {
    this.captions = [];
    this.progress = {};
    this.vessel = 'wiping';
    this.talking = false;
    if (this.phase !== 'ending') this.phase = 'ending';
    this.mic?.close();
    this.mic = null;
    this.player?.close();
    this.player = null;
    clearTimeout(this.receiptTimer);
    this.receiptTimer = setTimeout(() => {
      if (this.phase === 'ending') this.finish({ variant: 'missing', receipt: null });
    }, RECEIPT_WAIT_MS);
  }

  /** Hang up (or cancel while connecting). */
  hangup() {
    if (this.phase === 'connecting' && !this.ready) {
      this.cancel();
      return;
    }
    if (this.phase !== 'active') return;
    this.send({ type: 'hangup' });
    this.beginWipe();
  }

  /** Cancel before the call is open: nothing was said, so no receipt moment. */
  cancel() {
    this.gen++;
    if (this.ws && this.ws.readyState === WebSocket.OPEN) this.ws.send(JSON.stringify({ type: 'hangup' }));
    this.teardown();
    this.resetCallState();
    this.phase = 'idle';
    this.vessel = 'idle';
  }

  toggleMute() {
    if (this.phase !== 'active') return;
    this.muted = !this.muted;
    if (this.muted && this.talking) this.pttEnd();
    this.send({ type: this.muted ? 'mute' : 'unmute' });
  }

  pttBegin() {
    if (this.phase !== 'active' || this.talking || this.muted) return;
    this.talking = true;
    this.send({ type: 'ptt_begin' });
  }

  pttEnd() {
    if (!this.talking) return;
    this.talking = false;
    this.send({ type: 'ptt_end' });
  }

  /** Typed turn. Returns false when rate limited (1 per second) or not in a call. */
  say(text: string): boolean {
    const t = text.trim().slice(0, this.ready?.limits.say_max_chars ?? 500);
    if (!t || this.phase !== 'active') return false;
    const now = Date.now();
    if (now - this.lastSayAt < SAY_GAP_MS) return false;
    this.lastSayAt = now;
    this.send({ type: 'say', text: t });
    return true;
  }

  /** Mic or output level for the Vessel, sampled per animation frame. */
  level(): number {
    if (this.vessel === 'listening' && !this.muted) return this.mic?.level() ?? 0;
    if (this.vessel === 'speaking') return this.player?.level() ?? 0;
    return 0;
  }

  /** The Absolution moment is over: forget the receipt too. */
  dismissEnding() {
    this.ending = null;
    if (this.phase === 'absolution') {
      this.phase = 'idle';
      this.vessel = 'idle';
      this.persona = null;
    }
  }

  clearError() {
    this.error = null;
  }

  /** Route change / unmount / tab close: hang up if needed and release every device and socket. */
  destroy() {
    if (this.phase === 'active') this.send({ type: 'hangup' });
    this.gen++;
    this.teardown();
    this.resetCallState();
    this.ending = null;
    this.phase = 'idle';
    this.vessel = 'idle';
    this.persona = null;
  }

  private finish(e: { variant: Ending['variant']; receipt: WipeReceipt | null }) {
    clearTimeout(this.receiptTimer);
    const name = this.persona?.name ?? 'The vessel';
    this.teardown();
    this.resetCallState();
    this.ending = { personaName: name, receipt: e.receipt, variant: e.variant };
    this.phase = 'absolution';
    this.vessel = 'wiping';
  }

  private fail(err: CallError) {
    this.teardown();
    this.resetCallState();
    this.error = err;
    this.phase = 'idle';
    this.vessel = 'idle';
    this.persona = null;
  }

  private classify(e: unknown): CallError {
    if (e instanceof MicDeniedError) return { kind: 'mic-denied' };
    if (e instanceof ApiError) {
      const slug = problemSlug(e.problem);
      if (slug === 'call-active' || e.status === 409) return { kind: 'call-active' };
      if (slug === 'at-capacity') return { kind: 'at-capacity' };
      if (slug === 'engine-unavailable') return { kind: 'engine', detail: e.problem?.detail };
      if (e.status === 404) return { kind: 'gone' };
      return { kind: 'unreachable' };
    }
    if (e instanceof MicUnavailableError) return { kind: 'mic-missing' };
    if (e instanceof DOMException) return { kind: 'mic-missing' };
    return { kind: 'unreachable' };
  }

  private send(m: ClientMessage) {
    if (this.ws?.readyState === WebSocket.OPEN) this.ws.send(JSON.stringify(m));
  }

  private teardown() {
    clearTimeout(this.receiptTimer);
    clearTimeout(this.holdTimer);
    const ws = this.ws;
    this.ws = null;
    if (ws) {
      ws.onmessage = null;
      ws.onclose = null;
      if (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING) ws.close(1000);
    }
    this.mic?.close();
    this.mic = null;
    this.player?.close();
    this.player = null;
    const ctx = this.ctx;
    this.ctx = null;
    if (ctx && ctx.state !== 'closed') void ctx.close().catch(() => {});
  }

  private resetCallState() {
    this.captions = [];
    this.progress = {};
    this.ready = null;
    this.startedAt = null;
    this.muted = false;
    this.talking = false;
    this.latencyMs = null;
    this.resident = null;
    this.notice = null;
    this.holdUntil = 0;
    this.pendingState = null;
    this.gotReceipt = false;
    this.lastSayAt = 0;
  }
}
