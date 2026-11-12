import { SLOT, type Minutes } from './types';

export function fmt(m: Minutes): string {
  const h = Math.floor(m / 60);
  const mm = m % 60;
  const ampm = h >= 12 && h < 24 ? 'p' : 'a';
  const h12 = h % 12 === 0 ? 12 : h % 12;
  return mm === 0 ? `${h12}${ampm}` : `${h12}:${String(mm).padStart(2, '0')}${ampm}`;
}

export function fmt24(m: Minutes): string {
  return `${String(Math.floor(m / 60)).padStart(2, '0')}:${String(m % 60).padStart(2, '0')}`;
}

export function parse24(s: string): Minutes | null {
  const m = /^(\d{1,2}):(\d{2})$/.exec(s.trim());
  if (!m) return null;
  const h = Number(m[1]);
  const mm = Number(m[2]);
  if (h > 24 || mm > 59) return null;
  return h * 60 + mm;
}

export const hours = (start: Minutes, end: Minutes) => (end - start) / 60;

export function fmtHours(h: number): string {
  return Number.isInteger(h) ? `${h}h` : `${h.toFixed(1)}h`;
}

export function slotCount(open: Minutes, close: Minutes) {
  return Math.round((close - open) / SLOT);
}

export function snap(m: Minutes, step = SLOT) {
  return Math.round(m / step) * step;
}

export function addDays(iso: string, n: number): Date {
  const d = new Date(iso + 'T00:00:00');
  d.setDate(d.getDate() + n);
  return d;
}

export function dateLabel(iso: string, n: number) {
  return addDays(iso, n).toLocaleDateString('en-US', { month: 'short', day: 'numeric' });
}

/** Seeded PRNG (mulberry32) so demo data is identical on every load. */
export function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export const uid = () => Math.random().toString(36).slice(2, 10);
