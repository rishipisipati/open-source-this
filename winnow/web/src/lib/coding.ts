// Display helpers for coding state. No domain logic: the API decides codes, scores and groupings.
import type { Address, CodeSummary, Privileged } from './api/types';

/** Display id, e.g. 4812 -> "WIN-DOC-004812" (formatting only, ADR §8). */
export function docLabel(id: number): string {
  return `WIN-DOC-${String(id).padStart(6, '0')}`;
}

export function who(a: Address | null | undefined): string {
  if (!a) return 'Unknown sender';
  return a.name || a.addr;
}
export function addrLine(a: Address): string {
  return a.name ? `${a.name} <${a.addr}>` : a.addr;
}

export const BASIS_SHORT: Record<'attorney_client' | 'work_product', string> = { attorney_client: 'AC', work_product: 'WP' };
export const BASIS_LONG: Record<'attorney_client' | 'work_product', string> = {
  attorney_client: 'Attorney-client',
  work_product: 'Work product',
};

export type ChipKind = 'r' | 'nr' | 'p' | 'h' | 'u';
export interface Chip {
  kind: ChipKind;
  short: string;
  long: string;
}

/** Chips for a coded state, in fixed order: responsiveness, privilege, hot. */
export function chips(c: Pick<CodeSummary, 'responsive' | 'privileged' | 'hot'>): Chip[] {
  const out: Chip[] = [];
  if (c.responsive === true) out.push({ kind: 'r', short: 'R', long: 'Responsive' });
  else if (c.responsive === false) out.push({ kind: 'nr', short: 'NR', long: 'Not responsive' });
  if (c.privileged) out.push({ kind: 'p', short: `P·${BASIS_SHORT[c.privileged]}`, long: `Privileged · ${BASIS_SHORT[c.privileged]}` });
  if (c.hot) out.push({ kind: 'h', short: 'H', long: 'Hot' });
  if (out.length === 0) out.push({ kind: 'u', short: 'Uncoded', long: 'Uncoded' });
  return out;
}

/** Short plain-text summary for live regions and toasts. */
export function codeWords(c: Pick<CodeSummary, 'responsive' | 'privileged' | 'hot'>): string {
  return chips(c)
    .map((x) => x.long)
    .join(', ');
}

/** Optimistic summary of a draft (status mirrors the API's rule: responsive decides status). */
export function summaryFromDraft(d: { responsive: boolean | null; privileged: Privileged; hot: boolean }, tags: string[] = []): CodeSummary {
  return {
    status: d.responsive === true ? 'responsive' : d.responsive === false ? 'not_responsive' : 'uncoded',
    responsive: d.responsive,
    privileged: d.privileged,
    hot: d.hot,
    tags,
  };
}

export const RULE_LABEL: Record<string, string> = {
  counsel_domain: 'Counsel domain',
  counsel_address: 'Counsel address',
  phrase: 'Phrase',
  participant: 'Participant',
};
export const FIELD_LABEL: Record<string, string> = { from: 'From', to: 'To', cc: 'Cc', bcc: 'Bcc', subject: 'Subject', body: 'Body' };

/** Split text into plain / marked runs from server-provided UTF-16 offsets (never re-runs search). */
export function runs(text: string, highlights: { start: number; end: number }[], from = 0, to = text.length): { t: string; m: boolean }[] {
  const out: { t: string; m: boolean }[] = [];
  let pos = from;
  const hs = highlights.filter((h) => h.end > from && h.start < to).sort((a, b) => a.start - b.start);
  for (const h of hs) {
    const s = Math.max(h.start, pos);
    const e = Math.min(h.end, to);
    if (s > pos) out.push({ t: text.slice(pos, s), m: false });
    if (e > s) out.push({ t: text.slice(s, e), m: true });
    pos = Math.max(pos, e);
  }
  if (pos < to) out.push({ t: text.slice(pos, to), m: false });
  return out;
}

export interface Block {
  kind: 'para' | 'quote';
  start: number;
  end: number;
  lines: number;
}
const QUOTE_HEAD = /^On .{3,200} wrote:\s*$/;
/** Group body lines into paragraphs and quoted blocks (presentation only). */
export function blocks(text: string): Block[] {
  const out: Block[] = [];
  let off = 0;
  let cur: Block | null = null;
  for (const line of text.split('\n')) {
    const start = off;
    const end = off + line.length;
    off = end + 1;
    const blank = line.trim() === '';
    const quoted = line.startsWith('>') || QUOTE_HEAD.test(line.trim());
    if (blank) {
      if (cur?.kind === 'para') cur = null;
      continue;
    }
    const kind = quoted ? 'quote' : 'para';
    if (cur && cur.kind === kind) {
      cur.end = end;
      cur.lines += 1;
    } else {
      cur = { kind, start, end, lines: 1 };
      out.push(cur);
    }
  }
  return out;
}

export function bytes(n: number | null | undefined): string {
  if (n == null) return 'n/a';
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}
