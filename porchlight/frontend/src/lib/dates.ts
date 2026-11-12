// All calendar math is done on "day numbers" (days since the Unix epoch, UTC)
// so time zones and DST can never shift a stay by a night.

const MS = 86_400_000;

export function toDay(iso: string): number {
  const [y, m, d] = iso.split('-').map(Number);
  return Math.round(Date.UTC(y, m - 1, d) / MS);
}

export function fromDay(day: number): string {
  return new Date(day * MS).toISOString().slice(0, 10);
}

export function dateOf(day: number): Date {
  return new Date(day * MS);
}

const fmt = (opts: Intl.DateTimeFormatOptions) =>
  new Intl.DateTimeFormat('en-US', { timeZone: 'UTC', ...opts });

const shortFmt = fmt({ month: 'short', day: 'numeric' });
const longFmt = fmt({ weekday: 'short', month: 'short', day: 'numeric' });
const monthFmt = fmt({ month: 'long', year: 'numeric' });
const weekdayFmt = fmt({ weekday: 'narrow' });

export const shortDate = (day: number) => shortFmt.format(dateOf(day));
export const longDate = (day: number) => longFmt.format(dateOf(day));
export const monthYear = (day: number) => monthFmt.format(dateOf(day));
export const weekdayLetter = (day: number) => weekdayFmt.format(dateOf(day));
export const dayOfMonth = (day: number) => dateOf(day).getUTCDate();
export const isWeekend = (day: number) => {
  const w = dateOf(day).getUTCDay();
  return w === 0 || w === 6;
};

export function range(start: number, end: number) {
  return `${shortDate(start)} – ${shortDate(end)}`;
}

export function relativeTime(iso: string, now = Date.now()) {
  const diff = (now - new Date(iso).getTime()) / 1000;
  if (diff < 60) return 'just now';
  if (diff < 3600) return `${Math.floor(diff / 60)}m`;
  if (diff < 86400) return `${Math.floor(diff / 3600)}h`;
  return `${Math.floor(diff / 86400)}d`;
}

export const money = (n: number) =>
  new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD', maximumFractionDigits: 0 }).format(n);
