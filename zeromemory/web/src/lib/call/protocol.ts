// Call WebSocket protocol v1 (handoff/arch/ws-protocol.md). Types and pure helpers only.
import type { EngineMode } from '../api/types';

export type ServerState = 'connecting' | 'listening' | 'thinking' | 'speaking' | 'interrupted' | 'wiping';
export type TurnMode = 'auto' | 'ptt';
export type WipeReason = 'hangup' | 'idle_timeout' | 'max_duration' | 'server_shutdown' | 'engine_failure' | 'session_ended';
export type ModelCache = 'unloaded' | 'deferred' | 'kept' | 'not_supported' | 'sim';
export type ErrorCode =
  | 'bad_message'
  | 'rate_limited'
  | 'stt_failed'
  | 'llm_failed'
  | 'tts_failed'
  | 'model_missing'
  | 'engine_unavailable'
  | 'internal';

export interface ReadyEvent {
  type: 'ready';
  call_id: string;
  persona: { id: number; name: string };
  mode: EngineMode;
  in_rate: number;
  out_rate: number;
  limits: { idle_ms: number; max_call_ms: number; say_max_chars: number };
}
export interface StateEvent {
  type: 'state';
  state: ServerState;
  at_ms: number;
  utterance_id?: number;
}
export interface VadEvent {
  type: 'vad';
  speech: boolean;
}
export interface CaptionEvent {
  type: 'caption';
  role: 'user' | 'agent';
  utterance_id: number;
  text: string;
  final: boolean;
  sentence_ends?: number[];
  interrupted?: boolean;
}
export interface MetricsEvent {
  type: 'metrics';
  turn: number;
  eos_to_first_audio_ms: number;
  stt_ms: number;
  llm_first_sentence_ms: number;
  tts_first_chunk_ms: number;
}
export interface ResidentEvent {
  type: 'resident';
  audio_bytes: number;
  context_bytes: number;
  context_tokens: number;
  context_cap_tokens: number;
  turns: number;
}
export interface ErrorEvent {
  type: 'error';
  code: ErrorCode;
  message: string;
  fatal: boolean;
}
export interface WipeReceipt {
  type: 'wiped';
  reason: WipeReason;
  duration_ms: number;
  turns: number;
  audio_bytes_zeroed: number;
  context_tokens_dropped: number;
  model_cache: ModelCache;
}
export type ServerEvent = ReadyEvent | StateEvent | VadEvent | CaptionEvent | MetricsEvent | ResidentEvent | ErrorEvent | WipeReceipt;

export type ClientMessage =
  | { type: 'start'; protocol: 1; turn_mode: TurnMode }
  | { type: 'mute' }
  | { type: 'unmute' }
  | { type: 'ptt_begin' }
  | { type: 'ptt_end' }
  | { type: 'say'; text: string }
  | { type: 'played'; utterance_id: number }
  | { type: 'hangup' };

const EVENT_TYPES = new Set(['ready', 'state', 'vad', 'caption', 'metrics', 'resident', 'error', 'wiped']);

/** Parse a server text frame; unknown or malformed frames return null (ignored). */
export function parseEvent(text: string): ServerEvent | null {
  try {
    const v = JSON.parse(text) as { type?: unknown };
    if (v && typeof v === 'object' && typeof v.type === 'string' && EVENT_TYPES.has(v.type)) return v as ServerEvent;
  } catch {
    /* not JSON: ignore */
  }
  return null;
}

/** 12-byte agent-audio header (section 2). */
export interface AudioHeader {
  version: number;
  last: boolean;
  sentenceStart: boolean;
  sentence: number;
  utterance: number;
  seq: number;
}
export const AUDIO_HEADER_BYTES = 12;
export const MIC_RATE = 16000;
export const MIC_FRAME_SAMPLES = 320; // 20 ms at 16 kHz = 640 bytes
export const OUT_RATE = 24000;

export function parseAudioFrame(buf: ArrayBuffer): { header: AudioHeader; samples: Int16Array } | null {
  if (buf.byteLength < AUDIO_HEADER_BYTES) return null;
  const dv = new DataView(buf);
  const version = dv.getUint8(0);
  if (version !== 1) return null;
  const flags = dv.getUint8(1);
  const header: AudioHeader = {
    version,
    last: (flags & 1) !== 0,
    sentenceStart: (flags & 2) !== 0,
    sentence: dv.getUint16(2, true),
    utterance: dv.getUint32(4, true),
    seq: dv.getUint32(8, true),
  };
  const n = Math.floor((buf.byteLength - AUDIO_HEADER_BYTES) / 2);
  // Copy into an aligned buffer: samples start at byte 12, Int16Array views need even offsets (12 is) but
  // the slice also detaches us from the socket's buffer.
  const samples = new Int16Array(buf.slice(AUDIO_HEADER_BYTES, AUDIO_HEADER_BYTES + n * 2));
  return { header, samples };
}

/** Build a 12-byte header + PCM frame (used by the e2e fake server too). */
export function buildAudioFrame(h: Omit<AudioHeader, 'version'>, samples: Int16Array): ArrayBuffer {
  const out = new ArrayBuffer(AUDIO_HEADER_BYTES + samples.byteLength);
  const dv = new DataView(out);
  dv.setUint8(0, 1);
  dv.setUint8(1, (h.last ? 1 : 0) | (h.sentenceStart ? 2 : 0));
  dv.setUint16(2, h.sentence, true);
  dv.setUint32(4, h.utterance, true);
  dv.setUint32(8, h.seq, true);
  new Int16Array(out, AUDIO_HEADER_BYTES).set(samples);
  return out;
}

/** Spoken prefix of an agent caption given the sentence currently playing (section 4). */
export function spokenLength(text: string, sentenceEnds: number[] | undefined, playingSentence: number | null, finished: boolean): number {
  if (finished) return text.length;
  if (playingSentence == null || !sentenceEnds || sentenceEnds.length === 0) return 0;
  const end = sentenceEnds[Math.min(playingSentence, sentenceEnds.length - 1)] ?? 0;
  return Math.min(text.length, Math.max(0, end));
}

/** WebSocket URL for a ticket's ws_path: same origin as the API base (VITE_API_BASE) or the page. */
export function wsUrl(wsPath: string, apiBase: string, pageOrigin: string): string {
  const origin = apiBase ? new URL(apiBase, pageOrigin).origin : pageOrigin;
  return origin.replace(/^http/, 'ws') + wsPath;
}
