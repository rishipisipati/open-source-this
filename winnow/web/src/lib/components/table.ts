export type SortDir = 'ascending' | 'descending';
export type Sort = { key: string; dir: SortDir } | null;

export interface Column<T> {
  key: string;
  label: string;
  sortable?: boolean;
  align?: 'left' | 'right';
  /** Sort value (default: row[key]). */
  value?: (row: T) => string | number | boolean | null | undefined;
}

export function compare(a: unknown, b: unknown): number {
  if (a == null && b == null) return 0;
  if (a == null) return 1; // nulls last
  if (b == null) return -1;
  if (typeof a === 'number' && typeof b === 'number') return a - b;
  return String(a).localeCompare(String(b), undefined, { numeric: true, sensitivity: 'base' });
}
