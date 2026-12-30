/// <reference lib="webworker" />
// The only place file bytes and message text exist (ADR §1). Speaks protocol.ts and nothing else:
// no DOM, no network, no storage, no console output.
import { Engine, engine_version, initSync, sample_files } from '../wasm/pkg/tells_wasm.js';
import wasmB64 from 'virtual:tells-wasm';
import {
  PROTOCOL_VERSION,
  sampleFileId,
  type Choices,
  type ErrorCode,
  type FileId,
  type FileRef,
  type ProgressPhase,
  type Request,
  type SampleVariant,
  type WorkerEvent,
} from '../lib/protocol';
import { tzTable } from './tz';

declare const self: DedicatedWorkerGlobalScope;

function post(ev: WorkerEvent): void {
  self.postMessage(ev);
}

// ---------- wasm, initialised synchronously from the embedded bytes ----------
function base64ToBytes(b64: string): Uint8Array {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}
const wasm = initSync({ module: base64ToBytes(wasmB64) });

// ---------- File registry: handle -> File ----------
const files = new Map<number, { file: File; fileId: FileId }>();
let nextHandle = 1;
const reader = typeof FileReaderSync === 'function' ? new FileReaderSync() : null;

(globalThis as unknown as Record<string, unknown>).__tellsReadRange = (
  handle: number,
  offset: number,
  len: number,
  dst: Uint8Array,
): boolean => {
  const entry = files.get(handle);
  if (!entry || !reader) return false;
  try {
    const buf = reader.readAsArrayBuffer(entry.file.slice(offset, offset + len));
    if (buf.byteLength !== len) return false;
    dst.set(new Uint8Array(buf));
    return true;
  } catch {
    // NotFoundError / NotReadableError: deleted or changed on disk.
    return false;
  }
};

// ---------- engine state ----------
let engine: Engine | null = null;
let choices: Choices | null = null;
let currentFileId: FileId | null = null;
let dead = false;

function fail(code: ErrorCode, fileId: FileId | null = null): void {
  post({ type: 'error', code, fileId, fileType: null, recordIndex: null });
}

function classify(e: unknown): ErrorCode {
  if (e instanceof WebAssembly.RuntimeError) return 'engine_crashed';
  if (e instanceof RangeError) return 'out_of_memory';
  return 'bad_request';
}

function postView(): void {
  if (!engine) return;
  post({ type: 'view', view: JSON.parse(engine.view_json()) });
}

function applyTimezone(tz: string): void {
  if (!engine) return;
  const table = tzTable(tz) ?? tzTable('UTC') ?? new Float64Array(0);
  engine.set_timezone(tz, table);
}

// ---------- progress (throttled to at most 10/s) ----------
let lastProgress = 0;
function progress(
  phase: ProgressPhase,
  filesDone: number,
  filesTotal: number,
  bytesDone: number,
  bytesTotal: number,
  force = false,
): void {
  const now = performance.now();
  if (!force && now - lastProgress < 100) return;
  lastProgress = now;
  post({ type: 'progress', phase, filesDone, filesTotal, bytesDone, bytesTotal, currentFileId });
}

interface Pending {
  fileId: FileId;
  file: File;
  sample: boolean;
}

function expand(refs: FileRef[]): Pending[] {
  const out: Pending[] = [];
  for (const ref of refs) {
    if (ref.file) {
      out.push({ fileId: ref.fileId, file: ref.file, sample: false });
      continue;
    }
    const v: SampleVariant = ref.sample;
    const arr = sample_files(v) as unknown[];
    for (let i = 0; i < arr.length; i += 2) {
      const name = arr[i] as string;
      const bytes = arr[i + 1] as Uint8Array<ArrayBuffer>;
      // Same ids as scripts/wasm-demo.mjs: first file s-<variant>, then s-<variant>-<n>.
      const fileId = i === 0 ? sampleFileId(v) : `${sampleFileId(v)}-${i / 2}`;
      out.push({ fileId, file: new File([bytes], name), sample: true });
    }
  }
  return out;
}

function addFiles(refs: FileRef[]): void {
  if (!engine) return fail('bad_request');
  lastProgress = 0;
  currentFileId = null;
  progress('starting', 0, refs.length, 0, 0, true);
  const pending = expand(refs);
  const bytesTotal = pending.reduce((s, p) => s + p.file.size, 0);
  let before = 0;
  for (let i = 0; i < pending.length; i++) {
    const p = pending[i]!;
    const handle = nextHandle++;
    files.set(handle, { file: p.file, fileId: p.fileId });
    currentFileId = p.fileId;
    progress('reading', i, pending.length, before, bytesTotal, true);
    engine.add_file(handle, p.fileId, p.file.name, p.file.size, p.sample, (done: number) =>
      progress('parsing', i, pending.length, before + done, bytesTotal),
    );
    before += p.file.size;
  }
  currentFileId = null;
  progress('analysing', pending.length, pending.length, bytesTotal, bytesTotal, true);
  postView();
}

function wipe(): void {
  try {
    engine?.wipe();
    engine?.free();
  } catch {
    // Zero the memory below regardless.
  }
  engine = null;
  choices = null;
  files.clear();
  new Uint8Array(wasm.memory.buffer).fill(0);
  post({ type: 'wiped' });
}

// ---------- dispatch: strictly sequential, one answer per request (protocol.md) ----------
function handle(req: Request): void {
  switch (req.type) {
    case 'init':
      if (req.protocol !== PROTOCOL_VERSION) return fail('protocol_mismatch');
      if (!reader) return fail('bad_request');
      choices = structuredClone(req.choices);
      engine = new Engine(JSON.stringify(choices), req.quarantine);
      applyTimezone(choices.tz);
      return postView();
    case 'addFiles':
      return addFiles(req.files);
    case 'loadSample':
      return addFiles(req.variants.map((v) => ({ fileId: sampleFileId(v), file: null, sample: v })));
    case 'probe':
      return post({ type: 'probeResult', missing: engine ? engine.probe() : [] });
    case 'wipe':
      return wipe();
  }
  if (!engine || !choices) return fail('bad_request');
  switch (req.type) {
    case 'setTimezone':
      choices.tz = req.tz;
      applyTimezone(req.tz);
      break;
    case 'setHideNames':
      choices.hideNames = req.on;
      engine.set_hide_names(req.on);
      break;
    case 'setMe':
      choices.me = choices.me.filter((m) => m.threadKey !== req.threadKey);
      choices.me.push({ threadKey: req.threadKey, personKey: req.personKey });
      engine.set_choices(JSON.stringify(choices));
      break;
    case 'setDateOrder':
      choices.dateOrder = choices.dateOrder.filter((d) => d.fileId !== req.fileId);
      choices.dateOrder.push({ fileId: req.fileId, order: req.order });
      engine.set_choices(JSON.stringify(choices));
      break;
    case 'setMatch': {
      const [a, b] = req.a < req.b ? [req.a, req.b] : [req.b, req.a];
      choices.matches = choices.matches.filter((m) => !(m.a === a && m.b === b));
      if (req.decision !== 'clear') choices.matches.push({ a, b, decision: req.decision });
      engine.set_choices(JSON.stringify(choices));
      break;
    }
  }
  postView();
}

self.onmessage = (e: MessageEvent<Request>) => {
  if (dead) return;
  try {
    handle(e.data);
  } catch (err) {
    const code = classify(err);
    fail(code, currentFileId);
    // A trapped wasm instance cannot be trusted again; main rebuilds with a quarantine.
    if (code !== 'bad_request') dead = true;
  }
};

post({ type: 'ready', protocol: PROTOCOL_VERSION, engine: engine_version() });
