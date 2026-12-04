import type { OptionLabel } from '../../lib/api/client';

/** Local answer cache so a reload or a dropped connection never loses an answer. */
export interface Cached {
  choice: OptionLabel | null;
  flagged: boolean;
  pending: boolean;
}
const KEY = 'pl-attempt-cache';
const OVERVIEW = 'pl-delivery-overview';

export function loadCache(attemptKey: string): Record<number, Cached> {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? 'null') as { key: string; r: Record<number, Cached> } | null;
    return raw && raw.key === attemptKey ? raw.r : {};
  } catch {
    return {};
  }
}
export function saveCache(attemptKey: string, r: Record<number, Cached>): void {
  try {
    localStorage.setItem(KEY, JSON.stringify({ key: attemptKey, r }));
  } catch {
    /* storage full or blocked: server remains the source of truth */
  }
}
export function clearCache(): void {
  try {
    localStorage.removeItem(KEY);
    sessionStorage.removeItem(OVERVIEW);
  } catch {
    /* ignore */
  }
}
export function saveOverview(o: unknown): void {
  try {
    sessionStorage.setItem(OVERVIEW, JSON.stringify(o));
  } catch {
    /* ignore */
  }
}
export function loadOverview<T>(): T | null {
  try {
    return JSON.parse(sessionStorage.getItem(OVERVIEW) ?? 'null') as T | null;
  } catch {
    return null;
  }
}
