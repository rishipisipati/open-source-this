// Display mapping for the contract's Cell string (openapi `Cell`: "^q?[pfsx]*$").
// This follows the documented display rules verbatim; it does not classify tests.

export type CellKind = 'none' | 'pass' | 'retry' | 'fail' | 'broken' | 'skipped';
export interface CellView {
  kind: CellKind;
  quarantined: boolean;
  attempts: string[];
}

const WORD: Record<string, string> = { p: 'pass', f: 'fail', x: 'fail', s: 'skipped' };

export function readCell(cell: string): CellView {
  const quarantined = cell.startsWith('q');
  const a = quarantined ? cell.slice(1) : cell;
  const attempts = [...a].map((c) => WORD[c] ?? c);
  if (a.length === 0) return { kind: 'none', quarantined, attempts };
  const last = a[a.length - 1];
  let kind: CellKind;
  if ([...a].every((c) => c === 's')) kind = 'skipped';
  else if (last === 'x') kind = 'broken';
  else if (last === 'f') kind = 'fail';
  else if (/[fx]/.test(a)) kind = 'retry';
  else kind = 'pass';
  return { kind, quarantined, attempts };
}

export const KIND_LABEL: Record<CellKind, string> = {
  none: 'did not run',
  pass: 'pass',
  retry: 'fail then pass on retry',
  fail: 'fail',
  broken: 'fail (broken)',
  skipped: 'skipped',
};

export function cellLabel(v: CellView): string {
  return KIND_LABEL[v.kind] + (v.quarantined ? ', quarantined' : '');
}

/** CSS class for a cell; shared by the flake matrix and history strip. */
export function cellClass(v: CellView): string {
  return `hc hc-${v.kind}${v.quarantined ? ' hc-q' : ''}`;
}
