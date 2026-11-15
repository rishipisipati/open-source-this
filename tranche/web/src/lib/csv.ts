/**
 * RFC 4180 CSV helpers with spreadsheet formula-injection protection (C-003 #2).
 *
 * Export: a text cell whose first character is one of `= + - @ \t \r` is prefixed with `'`, so
 * Excel / Sheets show it as text instead of evaluating it. Numbers (JS numbers, or strings that are
 * plain decimals such as `-13.31` or `1e6`) are emitted untouched.
 * Import: a leading `'` followed by one of those characters is stripped, so export → import round-trips.
 */
export type CsvCell = string | number | null | undefined;

const TRIGGER = /^[=+\-@\t\r]/;
const PLAIN_NUMBER = /^[-+]?(\d+(\.\d*)?|\.\d+)([eE][-+]?\d+)?$/;

/** Neutralise one cell's leading formula trigger (before RFC 4180 quoting). */
export function escapeCsvCell(v: CsvCell): string {
  if (v === null || v === undefined) return '';
  if (typeof v === 'number') return String(v);
  if (TRIGGER.test(v) && !PLAIN_NUMBER.test(v)) return `'${v}`;
  return v;
}

/** Undo `escapeCsvCell` on an imported cell (after RFC 4180 unquoting). */
export function unescapeCsvCell(s: string): string {
  return s.length > 1 && s[0] === "'" && TRIGGER.test(s.slice(1)) ? s.slice(1) : s;
}

function quote(s: string): string {
  return /[",\r\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
}

/** RFC 4180 CSV with formula-injection protection on text cells. */
export function toCsv(rows: CsvCell[][]): string {
  return rows.map((r) => r.map((v) => quote(escapeCsvCell(v))).join(',')).join('\r\n') + '\r\n';
}

/** Minimal RFC 4180 parser (raw cells; apply `unescapeCsvCell` for display/round-trip). */
export function parseCsv(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = '';
  let q = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (q) {
      if (c === '"') {
        if (text[i + 1] === '"') {
          field += '"';
          i++;
        } else q = false;
      } else field += c;
    } else if (c === '"') q = true;
    else if (c === ',') {
      row.push(field);
      field = '';
    } else if (c === '\n' || c === '\r') {
      if (c === '\r' && text[i + 1] === '\n') i++;
      row.push(field);
      rows.push(row);
      row = [];
      field = '';
    } else field += c;
  }
  if (field !== '' || row.length > 0) {
    row.push(field);
    rows.push(row);
  }
  return rows;
}

/** Parse an imported CSV and strip the export-side formula guard from every cell. */
export function parseImportCsv(text: string): string[][] {
  return parseCsv(text).map((r) => r.map(unescapeCsvCell));
}
