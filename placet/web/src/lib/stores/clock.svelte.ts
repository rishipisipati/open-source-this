// One shared minute ticker for SLA countdowns. Remaining time = due_at - (as_of + time since load).
// The API decides the SLA state; the UI only counts down minutes.
class Clock {
  now = $state(Date.now());
  constructor() {
    setInterval(() => (this.now = Date.now()), 30_000);
  }
}
export const clock = new Clock();

/** Minutes left until `dueAt`, measured on the server clock (`asOf` at `loadedAt`). */
export function minutesLeft(dueAt: string, asOf: string, loadedAt: number, now: number): number {
  const serverNow = new Date(asOf).getTime() + (now - loadedAt);
  return Math.floor((new Date(dueAt).getTime() - serverNow) / 60_000);
}

/** 3125 -> "2d 4h", 312 -> "5h 12m", 45 -> "45m". */
export function span(min: number): string {
  const m = Math.max(0, min);
  const d = Math.floor(m / 1440);
  const h = Math.floor((m % 1440) / 60);
  const r = m % 60;
  if (d > 0) return h ? `${d}d ${h}h` : `${d}d`;
  if (h > 0) return r ? `${h}h ${r}m` : `${h}h`;
  return `${r}m`;
}
