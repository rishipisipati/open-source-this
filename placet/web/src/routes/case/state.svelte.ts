// Case review state: one instance per open case. Holds UI state only (selection, focus, preview,
// drafts); every evaluation comes from the API (GET case, POST evaluate, evidence/override writes).
import { api, ApiError, reason, unwrap } from '../../lib/api/client';
import type {
  CaseDetail,
  CriteriaGroup,
  CriteriaNode,
  CriterionResult,
  DecisionAction,
  EvaluateRequest,
  Evaluation,
  Finding,
  GroupResult,
} from '../../lib/api/types';
import { toasts } from '../../lib/stores/toast.svelte';

export type Row =
  | { kind: 'group'; key: string; depth: number; node: CriteriaGroup }
  | { kind: 'leaf'; key: string; depth: number; text: string };

export interface Pending {
  docId: number;
  start: number;
  end: number;
  /** Viewport position for the assign menu. */
  x: number;
  y: number;
}

export interface Span {
  docId: number;
  start: number;
  end: number;
}

export interface OverrideDraft {
  key: string;
  status: 'met' | 'not_met';
  reason: string;
  error: string | null;
  saving: boolean;
}

const MAX_SPAN = 2000;

function flatten(node: CriteriaNode, depth: number, out: Row[]) {
  if (node.type === 'group') {
    out.push({ kind: 'group', key: node.key, depth, node });
    for (const c of node.children) flatten(c, depth + 1, out);
  } else {
    out.push({ kind: 'leaf', key: node.key, depth, text: node.text });
  }
}

export function isConflict(e: unknown, slug: string): boolean {
  return e instanceof ApiError && e.status === 409 && (e.problem?.type ?? '').endsWith(slug);
}

export class CaseState {
  detail = $state<CaseDetail | null>(null);
  loading = $state(true);
  error = $state<string | null>(null);
  notFound = $state(false);
  loadedAt = $state(Date.now());

  evaluation = $state<Evaluation | null>(null);
  version = $state(0);
  preview = $state<Evaluation | null>(null);
  previewing = $state(false);
  saving = $state(false);
  conflict = $state(false);

  docIndex = $state(0);
  focusedKey = $state<string | null>(null);
  active = $state<Span | null>(null);
  pending = $state<Pending | null>(null);
  dragging = $state(false);
  dropKey = $state<string | null>(null);
  draft = $state<OverrideDraft | null>(null);
  dialog = $state<DecisionAction | null>(null);

  private previewTimer: ReturnType<typeof setTimeout> | undefined;
  private previewSeq = 0;

  constructor(readonly id: number) {}

  get shown(): Evaluation | null {
    return this.preview ?? this.evaluation;
  }
  rows = $derived.by(() => {
    const out: Row[] = [];
    if (this.detail) flatten(this.detail.policy.tree, 0, out);
    return out;
  });
  leafText = $derived(new Map(this.rows.flatMap((r) => (r.kind === 'leaf' ? [[r.key, r.text] as const] : []))));
  criteria = $derived.by(() => {
    const m = new Map<string, CriterionResult>();
    for (const c of this.shown?.criteria ?? []) m.set(c.key, c);
    return m;
  });
  groups = $derived.by(() => {
    const m = new Map<string, GroupResult>();
    for (const g of this.shown?.groups ?? []) m.set(g.key, g);
    return m;
  });
  /** Leaves in tree order (numbers from the API). */
  leaves = $derived((this.shown?.criteria ?? []).slice().sort((a, b) => a.number - b.number));
  editable = $derived(Boolean(this.detail?.editable) && !this.conflict);
  doc = $derived(this.detail?.documents[this.docIndex] ?? null);
  hasFindings = $derived((this.evaluation?.criteria ?? []).some((c) => c.findings.length > 0));

  async load() {
    this.loading = true;
    this.error = null;
    this.notFound = false;
    try {
      const d = await unwrap(api.GET('/api/cases/{caseId}', { params: { path: { caseId: this.id } } }));
      this.detail = d;
      this.evaluation = d.evaluation;
      this.version = d.version;
      this.loadedAt = Date.now();
      this.preview = null;
      this.conflict = false;
      this.draft = null;
      this.pending = null;
      if (this.docIndex >= d.documents.length) this.docIndex = 0;
      if (!this.focusedKey || !d.evaluation.criteria.some((c) => c.key === this.focusedKey)) {
        this.focusedKey = d.evaluation.criteria[0]?.key ?? null;
      }
    } catch (e) {
      if (e instanceof ApiError && e.status === 404) this.notFound = true;
      else this.error = reason(e);
    } finally {
      this.loading = false;
    }
  }

  /** Saved reviewer inputs, as the evaluate endpoint expects them. */
  private savedInputs(): EvaluateRequest {
    const attachments: EvaluateRequest['attachments'] = [];
    const overrides: EvaluateRequest['overrides'] = [];
    for (const c of this.evaluation?.criteria ?? []) {
      for (const f of c.findings) {
        if (f.kind === 'reviewer' && f.attachment_id != null) {
          attachments.push({ criterion_key: c.key, document_id: f.document_id, start: f.start, end: f.end });
        }
      }
      if (c.override) overrides.push({ criterion_key: c.key, status: c.override.status });
    }
    return { attachments, overrides };
  }

  /** Debounced (150 ms) live re-evaluation of a proposed change; saves nothing. */
  requestPreview(change: { attach?: { key: string; span: Span }; override?: { key: string; status: 'met' | 'not_met' } } | null) {
    clearTimeout(this.previewTimer);
    const my = ++this.previewSeq;
    if (!change || !this.editable) {
      this.preview = null;
      this.previewing = false;
      return;
    }
    this.previewing = true;
    this.previewTimer = setTimeout(async () => {
      const body = this.savedInputs();
      if (change.attach) {
        const { key, span } = change.attach;
        body.attachments.push({ criterion_key: key, document_id: span.docId, start: span.start, end: span.end });
      }
      if (change.override) {
        const o = change.override;
        body.overrides = body.overrides.filter((x) => x.criterion_key !== o.key);
        body.overrides.push({ criterion_key: o.key, status: o.status });
      }
      try {
        const r = await unwrap(api.POST('/api/cases/{caseId}/evaluate', { params: { path: { caseId: this.id } }, body }));
        if (my === this.previewSeq) this.preview = r.evaluation;
      } catch {
        if (my === this.previewSeq) this.preview = null;
      } finally {
        if (my === this.previewSeq) this.previewing = false;
      }
    }, 150);
  }

  private applied(r: { version: number; evaluation: Evaluation }) {
    this.evaluation = r.evaluation;
    this.version = r.version;
    this.requestPreview(null);
  }

  private failed(e: unknown, message: string) {
    if (isConflict(e, 'case-decided') || isConflict(e, 'stale-version')) this.conflict = true;
    else toasts.error(message);
  }

  numberOf(key: string): number {
    return this.criteria.get(key)?.number ?? 0;
  }

  setPending(p: Pending | null) {
    if (p && p.end - p.start > MAX_SPAN) {
      toasts.warn('Select 2,000 characters or fewer.');
      p = null;
    }
    this.pending = p;
    if (!p) this.requestPreview(null);
  }

  clearSelection() {
    window.getSelection()?.removeAllRanges();
    this.setPending(null);
  }

  async attach(key: string, span?: Span) {
    const s = span ?? this.pending;
    if (!s || !this.editable || this.saving) return;
    const n = this.numberOf(key);
    this.saving = true;
    try {
      const r = await unwrap(
        api.POST('/api/cases/{caseId}/evidence', {
          params: { path: { caseId: this.id } },
          body: { criterion_key: key, document_id: s.docId, start: s.start, end: s.end },
        }),
      );
      this.clearSelection();
      this.applied(r);
      this.focusedKey = key;
      const attachmentId = r.attachment_id;
      toasts.success(
        `Evidence added to criterion ${n}`,
        attachmentId != null ? { label: 'Undo', run: () => void this.removeEvidence(attachmentId) } : undefined,
      );
    } catch (e) {
      if (e instanceof ApiError && e.status === 422) toasts.error(e.message);
      else this.failed(e, "The evidence wasn't saved. Try again.");
    } finally {
      this.saving = false;
      this.dragging = false;
      this.dropKey = null;
    }
  }

  async removeEvidence(attachmentId: number) {
    if (!this.editable) return;
    this.saving = true;
    try {
      const r = await unwrap(
        api.DELETE('/api/cases/{caseId}/evidence/{attachmentId}', { params: { path: { caseId: this.id, attachmentId } } }),
      );
      this.applied(r);
      toasts.info('Evidence removed');
    } catch (e) {
      this.failed(e, "The evidence wasn't removed. Try again.");
    } finally {
      this.saving = false;
    }
  }

  startOverride(key: string, status: 'met' | 'not_met') {
    if (!this.editable) return;
    this.focusedKey = key;
    this.draft = { key, status, reason: this.draft?.key === key ? this.draft.reason : '', error: null, saving: false };
    this.requestPreview({ override: { key, status } });
  }

  cancelOverride() {
    this.draft = null;
    this.requestPreview(null);
  }

  async saveOverride() {
    const d = this.draft;
    if (!d || d.saving) return;
    if (!d.reason.trim()) {
      d.error = 'Write a reason for the override.';
      return;
    }
    d.saving = true;
    try {
      const r = await unwrap(
        api.PUT('/api/cases/{caseId}/overrides/{criterionKey}', {
          params: { path: { caseId: this.id, criterionKey: d.key } },
          body: { status: d.status, reason: d.reason.trim() },
        }),
      );
      this.draft = null;
      this.applied(r);
      toasts.success(`Override saved for criterion ${this.numberOf(d.key)}`);
    } catch (e) {
      if (e instanceof ApiError && e.status === 422) d.error = e.fieldErrors('reason')[0] ?? e.message;
      else this.failed(e, "The override wasn't saved. Try again.");
    } finally {
      if (this.draft) this.draft.saving = false;
    }
  }

  async clearOverride(key: string) {
    if (!this.editable) return;
    this.saving = true;
    try {
      const r = await unwrap(
        api.DELETE('/api/cases/{caseId}/overrides/{criterionKey}', { params: { path: { caseId: this.id, criterionKey: key } } }),
      );
      this.applied(r);
      toasts.info(`Override cleared for criterion ${this.numberOf(key)}`);
    } catch (e) {
      this.failed(e, "The override wasn't cleared. Try again.");
    } finally {
      this.saving = false;
    }
  }

  /** Focus a finding: switch to its document and highlight its span. */
  showFinding(f: Finding) {
    const i = this.detail?.documents.findIndex((d) => d.id === f.document_id) ?? -1;
    if (i >= 0) this.docIndex = i;
    this.active = { docId: f.document_id, start: f.start, end: f.end };
  }

  /** Next finding of the focused criterion (Enter / e). */
  nextFinding() {
    const c = this.focusedKey ? this.criteria.get(this.focusedKey) : null;
    if (!c || c.findings.length === 0) return;
    const a = this.active;
    const i = a ? c.findings.findIndex((f) => f.document_id === a.docId && f.start === a.start && f.end === a.end) : -1;
    const next = c.findings[(i + 1) % c.findings.length];
    if (next) this.showFinding(next);
  }

  moveFocus(step: number) {
    const ls = this.leaves;
    if (!ls.length) return;
    const i = ls.findIndex((c) => c.key === this.focusedKey);
    const next = ls[Math.max(0, Math.min(ls.length - 1, i < 0 ? 0 : i + step))];
    if (next) this.focusedKey = next.key;
  }
}
