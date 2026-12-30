// Main-thread side of the engine (ADR §4). Holds File handles, Choices and the last ViewModel;
// starts and terminates workers. Never reads file bytes and never does metric maths.
import {
  DEMO_SAMPLE,
  PROTOCOL_VERSION,
  sampleFileId,
  type Choices,
  type DateOrder,
  type ExportSummary,
  type FileId,
  type FileRef,
  type PersonKey,
  type Request,
  type ThreadKey,
  type ViewModel,
  type WorkerEvent,
} from './protocol';

export type Status = 'booting' | 'empty' | 'importing' | 'ready' | 'crashed';
export type Progress = Extract<WorkerEvent, { type: 'progress' }>;

/** FNV-1a 64 of `${name}\0${size}\0${lastModified}` (protocol.md "Ids"). */
export function fileIdOf(file: File): FileId {
  const bytes = new TextEncoder().encode(`${file.name}\0${file.size}\0${file.lastModified}`);
  let h = 0xcbf29ce484222325n;
  for (const b of bytes) {
    h ^= BigInt(b);
    h = (h * 0x100000001b3n) & 0xffffffffffffffffn;
  }
  return 'f' + h.toString(16).padStart(16, '0');
}

function browserTz(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
  } catch {
    return 'UTC';
  }
}

function freshChoices(hideNames = false, tz = browserTz()): Choices {
  return { tz, hideNames, me: [], dateOrder: [], matches: [] };
}

/** Does `fileId` belong to this committed ref? Sample variants can expand to several files. */
function refOwns(ref: FileRef, fileId: FileId): boolean {
  return fileId === ref.fileId || (ref.sample !== null && fileId.startsWith(ref.fileId + '-'));
}

const WIPE_TIMEOUT_MS = 500;
const PROBE_EVERY_MS = 4000;

class EngineClient {
  view = $state.raw<ViewModel | null>(null);
  status = $state<Status>('empty');
  progress = $state.raw<Progress | null>(null);
  /** A settings change is being recomputed. */
  busy = $state(false);
  /** Label of the export being removed, for the progress line. */
  removing = $state<string | null>(null);
  choices = $state.raw<Choices>(freshChoices());
  toast = $state<string | null>(null);
  /** Why the last import produced nothing, if it did. */
  importFailed = $state(false);
  /** Files are being read again after a removal or crash; the last view was cleared. */
  rebuilding = $state(false);

  #worker: Worker | null = null;
  #gen = 0;
  #ready = false;
  #outbox: Request[] = [];
  /** Files whose view has been received, in the order they were added. */
  #committed: FileRef[] = [];
  /** Batches sent but not yet answered (dropped on cancel). */
  #inflight: FileRef[] = [];
  /** One entry per request that the worker will answer with a view, in send order. */
  #expect: { kind: 'init' | 'import' | 'setting'; batch: FileRef[] }[] = [];
  #quarantine: FileId[] = [];
  #afterView: ((v: ViewModel) => void) | null = null;
  #onWiped: (() => void) | null = null;
  #objectUrls = new Set<string>();
  #probeTimer: ReturnType<typeof setInterval> | null = null;
  #pendingToast: string | null = null;

  /** No worker runs until there is something to read (and none after a wipe). */
  start(): void {
    addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible') this.probe();
    });
    addEventListener('focus', () => this.probe());
    // A page restored from the back/forward cache comes back empty.
    addEventListener('pageshow', (e: PageTransitionEvent) => {
      if (e.persisted) location.reload();
    });
    this.#probeTimer = setInterval(() => {
      if (document.visibilityState === 'visible') this.probe();
    }, PROBE_EVERY_MS);
  }

  // ---------- worker lifecycle ----------
  #spawn(replay: FileRef[]): void {
    this.#worker?.terminate();
    const gen = ++this.#gen;
    this.#ready = false;
    this.#outbox = [];
    this.#expect = [];
    this.busy = false;
    const w = new Worker(new URL('../worker/worker.ts', import.meta.url), { type: 'module' });
    w.onmessage = (e: MessageEvent<WorkerEvent>) => {
      if (gen === this.#gen) this.#onEvent(e.data);
    };
    w.onerror = (e) => {
      e.preventDefault();
      if (gen === this.#gen) this.status = 'crashed';
    };
    this.#worker = w;
    this.#send(
      { type: 'init', protocol: PROTOCOL_VERSION, choices: this.choices, quarantine: [...this.#quarantine] },
      'init',
    );
    if (replay.length > 0) {
      this.status = 'importing';
      this.progress = null;
      this.#send({ type: 'addFiles', files: replay }, 'import', replay);
    }
  }

  #send(req: Request, expect: 'init' | 'import' | 'setting' | null = null, batch: FileRef[] = []): void {
    if (!this.#worker) return;
    if (expect) this.#expect.push({ kind: expect, batch });
    if (!this.#ready) {
      this.#outbox.push(req);
      return;
    }
    this.#worker.postMessage(req);
  }

  #onEvent(ev: WorkerEvent): void {
    switch (ev.type) {
      case 'ready':
        if (ev.protocol !== PROTOCOL_VERSION) {
          this.status = 'crashed';
          return;
        }
        this.#ready = true;
        for (const req of this.#outbox.splice(0)) this.#worker?.postMessage(req);
        return;
      case 'progress':
        this.progress = ev;
        return;
      case 'view': {
        const answered = this.#expect.shift();
        let failed = false;
        if (answered?.kind === 'import') {
          const done = new Set(answered.batch.map((r) => r.fileId));
          this.#committed.push(...answered.batch);
          this.#inflight = this.#inflight.filter((r) => !done.has(r.fileId));
          failed = ev.view.state !== 'ready';
        }
        this.view = ev.view;
        this.busy = this.#expect.some((e) => e.kind === 'setting');
        if (this.#expect.some((e) => e.kind !== 'setting')) return; // more reading to come
        this.progress = null;
        this.removing = null;
        this.rebuilding = false;
        this.status = ev.view.state === 'ready' ? 'ready' : 'empty';
        if (answered?.kind === 'import') this.importFailed = failed;
        if (failed) this.#dropAllFiles();
        const after = this.#afterView;
        this.#afterView = null;
        after?.(ev.view);
        return;
      }
      case 'probeResult':
        if (ev.missing.length > 0) this.#removeMissing(ev.missing);
        return;
      case 'error':
        if (ev.code === 'engine_crashed' && ev.fileId && !this.#quarantine.includes(ev.fileId)) {
          // Rebuild with the crashing file recorded as skipped (never read again).
          this.#quarantine.push(ev.fileId);
          const replay = [...this.#committed, ...this.#inflight];
          this.#committed = [];
          this.#inflight = replay;
          this.#spawn(replay);
          return;
        }
        this.#expect.shift();
        this.status = 'crashed';
        this.busy = false;
        return;
      case 'wiped':
        this.#onWiped?.();
        return;
    }
  }

  // ---------- imports ----------
  addFiles(list: Iterable<File>): void {
    const known = new Set([...this.#committed, ...this.#inflight].map((r) => r.fileId));
    const batch: FileRef[] = [];
    for (const file of list) {
      const fileId = fileIdOf(file);
      if (known.has(fileId)) continue;
      known.add(fileId);
      batch.push({ fileId, file, sample: null });
    }
    if (batch.length === 0) return;
    this.#importBatch(batch);
  }

  #ensureWorker(): void {
    if (!this.#worker) this.#spawn([]);
  }

  loadSample(): void {
    const batch: FileRef[] = DEMO_SAMPLE.filter(
      (v) => !this.#committed.some((r) => r.sample === v),
    ).map((v) => ({ fileId: sampleFileId(v), file: null, sample: v }));
    if (batch.length === 0) return;
    this.#ensureWorker();
    this.#inflight.push(...batch);
    this.status = 'importing';
    this.progress = null;
    this.importFailed = false;
    this.#send({ type: 'loadSample', variants: batch.map((r) => r.sample!) }, 'import', batch);
  }

  #importBatch(batch: FileRef[]): void {
    this.#ensureWorker();
    this.#inflight.push(...batch);
    this.status = 'importing';
    this.progress = null;
    this.importFailed = false;
    this.#send({ type: 'addFiles', files: batch }, 'import', batch);
  }

  /** Cancel = terminate and rebuild without the batch being read. */
  cancel(): void {
    this.#inflight = [];
    this.#rebuild();
    if (this.#committed.length === 0) this.toast = 'Import cancelled. Nothing was kept.';
  }

  // ---------- removal ----------
  removeExport(exportId: string): void {
    const ex = this.view?.exports.find((e) => e.exportId === exportId);
    if (!ex) return;
    this.removing = ex.label;
    this.#remove(ex.fileIds, `${ex.label} was removed.`);
  }

  #removeMissing(missing: FileId[]): void {
    const hit = (this.view?.exports ?? []).filter((e) => e.fileIds.some((f) => missing.includes(f)));
    const ids = new Set<FileId>(missing);
    for (const e of hit) for (const f of e.fileIds) ids.add(f);
    const names = hit.map((e) => e.label);
    const msg =
      names.length === 1
        ? `${names[0]} is no longer on disk, so it was removed here too.`
        : 'Some files are no longer on disk, so they were removed here too.';
    this.#remove([...ids], msg);
  }

  #remove(fileIds: FileId[], toast: string): void {
    const drop = (r: FileRef) => fileIds.some((f) => refOwns(r, f));
    this.#committed = this.#committed.filter((r) => !drop(r));
    this.#inflight = this.#inflight.filter((r) => !drop(r));
    this.#quarantine = this.#quarantine.filter(
      (q) => this.#committed.some((r) => refOwns(r, q)) || this.#inflight.some((r) => refOwns(r, q)),
    );
    const removedIds = new Set(fileIds);
    this.choices = {
      ...this.choices,
      dateOrder: this.choices.dateOrder.filter((d) => !removedIds.has(d.fileId)),
    };
    this.#pendingToast = toast;
    this.#afterView = (v) => {
      this.toast = toast;
      this.#pruneChoices(v);
    };
    this.#rebuild();
  }

  /** Drop choices whose threads, people or files are gone, then rebuild once more if any were. */
  #pruneChoices(v: ViewModel): void {
    const threads = new Set(v.prompts.whoIsYou.map((p) => p.threadKey));
    const files = new Set(v.prompts.dateOrder.map((p) => p.fileId));
    const pairs = new Set(v.matches.map((m) => `${m.a} ${m.b}`));
    const c = this.choices;
    const next: Choices = {
      ...c,
      me: c.me.filter((m) => threads.has(m.threadKey)),
      dateOrder: c.dateOrder.filter((d) => files.has(d.fileId)),
      matches: c.matches.filter((m) => pairs.has(`${m.a} ${m.b}`) || pairs.has(`${m.b} ${m.a}`)),
    };
    const changed =
      next.me.length !== c.me.length ||
      next.dateOrder.length !== c.dateOrder.length ||
      next.matches.length !== c.matches.length;
    this.choices = next;
    if (changed) this.#rebuild();
  }

  #rebuild(): void {
    const keep = this.#committed;
    this.#committed = [];
    this.#inflight = [...keep];
    this.view = null;
    this.rebuilding = keep.length > 0;
    if (keep.length === 0) {
      // Nothing left to read: no worker at all, back to Start.
      this.#dropAllFiles();
      this.#worker?.terminate();
      this.#worker = null;
      this.#gen++;
      this.#expect = [];
      this.busy = false;
      this.progress = null;
      this.removing = null;
      this.status = 'empty';
      const after = this.#afterView;
      this.#afterView = null;
      if (after) this.toast = this.#pendingToast;
      return;
    }
    this.#spawn(keep);
  }

  #dropAllFiles(): void {
    this.#committed = [];
    this.#inflight = [];
    this.#quarantine = [];
    this.choices = freshChoices(this.choices.hideNames, this.choices.tz);
  }

  probe(): void {
    if (!this.#worker) return;
    if (this.status !== 'ready' || this.busy || !this.#ready) return;
    if (!this.#committed.some((r) => r.file !== null)) return;
    this.#send({ type: 'probe' });
  }

  // ---------- settings (worker recomputes) ----------
  setHideNames(on: boolean): void {
    this.choices = { ...this.choices, hideNames: on };
    this.#setting({ type: 'setHideNames', on });
  }

  setTimezone(tz: string): void {
    this.choices = { ...this.choices, tz };
    this.#setting({ type: 'setTimezone', tz });
  }

  setMe(threadKey: ThreadKey, personKey: PersonKey | null): void {
    const me = this.choices.me.filter((m) => m.threadKey !== threadKey);
    me.push({ threadKey, personKey });
    this.choices = { ...this.choices, me };
    this.#setting({ type: 'setMe', threadKey, personKey });
  }

  setDateOrder(fileId: FileId, order: DateOrder): void {
    const dateOrder = this.choices.dateOrder.filter((d) => d.fileId !== fileId);
    dateOrder.push({ fileId, order });
    this.choices = { ...this.choices, dateOrder };
    this.#setting({ type: 'setDateOrder', fileId, order });
  }

  setMatch(a: PersonKey, b: PersonKey, decision: 'confirm' | 'reject' | 'clear'): void {
    const [x, y] = a < b ? [a, b] : [b, a];
    const matches = this.choices.matches.filter((m) => !(m.a === x && m.b === y));
    if (decision !== 'clear') matches.push({ a: x, b: y, decision });
    this.choices = { ...this.choices, matches };
    this.#setting({ type: 'setMatch', a: x, b: y, decision });
  }

  #setting(req: Request): void {
    if (!this.#worker || this.status === 'crashed') return; // replayed by init on the next worker
    this.busy = true;
    this.#send(req, 'setting');
  }

  exportOf(fileId: FileId): ExportSummary | null {
    return this.view?.exports.find((e) => e.fileIds.includes(fileId)) ?? null;
  }

  // ---------- wipe everything ----------
  async wipeEverything(): Promise<void> {
    const w = this.#worker;
    if (this.#probeTimer) clearInterval(this.#probeTimer);
    if (w && this.#ready) {
      await new Promise<void>((resolve) => {
        const t = setTimeout(resolve, WIPE_TIMEOUT_MS);
        this.#onWiped = () => {
          clearTimeout(t);
          resolve();
        };
        w.postMessage({ type: 'wipe' } satisfies Request);
      });
    }
    w?.terminate();
    this.#gen++;
    this.#worker = null;
    this.#onWiped = null;
    for (const u of this.#objectUrls) URL.revokeObjectURL(u);
    this.#objectUrls.clear();
    this.#committed = [];
    this.#inflight = [];
    this.#quarantine = [];
    this.view = null;
    this.progress = null;
    this.choices = freshChoices();
    // A new document: the old one's heap, DOM and File handles go with it.
    location.replace('/?wiped');
  }
}

export const engine = new EngineClient();
