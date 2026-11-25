// Display formatting for footage times (integer ms). No domain math here.
export const FRAME_MS = 40;

function parts(ms: number) {
  const a = Math.max(0, Math.round(ms));
  return { m: Math.floor(a / 60000), s: Math.floor((a % 60000) / 1000), ms: a % 1000 };
}
/** "12:34.560" */
export function tc(ms: number): string {
  const p = parts(ms);
  return `${p.m}:${String(p.s).padStart(2, '0')}.${String(p.ms).padStart(3, '0')}`;
}
/** "12:34" */
export function mmss(ms: number): string {
  const p = parts(ms);
  return `${p.m}:${String(p.s).padStart(2, '0')}`;
}
/** "6.64 s" */
export function secs(ms: number): string {
  return `${(ms / 1000).toFixed(2)} s`;
}
/** "12 minutes 34 seconds" for aria-valuetext. */
export function spoken(ms: number): string {
  const p = parts(ms);
  return `${p.m} minute${p.m === 1 ? '' : 's'} ${p.s} second${p.s === 1 ? '' : 's'}`;
}
/** Parse "mm:ss" or "mm:ss.mmm" or plain seconds into ms; null when invalid. */
export function parseTc(v: string): number | null {
  const t = v.trim();
  if (!t) return null;
  const m = /^(\d+):(\d{1,2})(?:\.(\d{1,3}))?$/.exec(t);
  if (m) return Number(m[1]) * 60000 + Number(m[2]) * 1000 + Number((m[3] ?? '0').padEnd(3, '0'));
  const n = Number(t);
  return Number.isFinite(n) && n >= 0 ? Math.round(n * 1000) : null;
}
export function periodName(p: number): string {
  return p === 1 ? '1st half' : p === 2 ? '2nd half' : p === 3 ? 'Extra time 1' : 'Extra time 2';
}
export function matchTitle(m: { name: string; opponent: string }): string {
  return m.opponent ? `${m.name} v ${m.opponent}` : m.name;
}
