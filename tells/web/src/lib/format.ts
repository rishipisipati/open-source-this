// Display formatting only. Values arrive computed and in the chosen timezone; nothing here
// does timezone maths or recomputes a metric.
import type { App, Channel, ChartUnit, DateRange, SourceKind } from './protocol';

const MONTHS = [
  'January', 'February', 'March', 'April', 'May', 'June',
  'July', 'August', 'September', 'October', 'November', 'December',
];
export const WEEKDAYS = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];
export const WEEKDAYS_SHORT = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

const nf = new Intl.NumberFormat('en-GB');
export const num = (n: number): string => nf.format(n);

/** "2024-03" or "2024-03-09" -> "March 2024" */
export function month(s: string | null | undefined): string {
  if (!s) return '';
  const [y, m] = s.split('-');
  const i = Number(m) - 1;
  return MONTHS[i] ? `${MONTHS[i]} ${y}` : s;
}
export function monthShort(s: string): string {
  const [y, m] = s.split('-');
  return `${(MONTHS[Number(m) - 1] ?? '').slice(0, 3)} ${y}`;
}
/** "2024-03-09" -> "9 March 2024" */
export function day(s: string | null | undefined): string {
  if (!s) return '';
  const [y, m, d] = s.split('-');
  const i = Number(m) - 1;
  return MONTHS[i] ? `${Number(d)} ${MONTHS[i]} ${y}` : s;
}
export function range(r: DateRange | null | undefined): string {
  if (!r) return '';
  const a = month(r.from);
  const b = month(r.to);
  return a === b ? a : `${a} to ${b}`;
}
export function pct(permille: number | null | undefined): string {
  if (permille == null) return '';
  return `${Math.round(permille / 10)}%`;
}
export function duration(sec: number | null | undefined): string {
  if (sec == null) return '';
  if (sec < 90) return `${Math.max(1, Math.round(sec / 60))}\u00a0min`;
  if (sec < 5400) return `${Math.round(sec / 60)}\u00a0min`;
  if (sec < 129600) return `${Math.round(sec / 3600)}\u00a0h`;
  return `${Math.round(sec / 86400)}\u00a0days`;
}
export function value(v: number, unit: ChartUnit): string {
  if (unit === 'permille') return pct(v);
  if (unit === 'seconds') return duration(v);
  return num(v);
}
/** 0..23 -> "9 pm" */
export function hour(h: number): string {
  const x = ((h % 24) + 24) % 24;
  if (x === 0) return 'midnight';
  if (x === 12) return 'noon';
  return x < 12 ? `${x}\u00a0am` : `${x - 12}\u00a0pm`;
}

export const CHANNEL_LABEL: Record<Channel, string> = {
  messenger: 'Messenger',
  messenger_e2ee: 'Encrypted Messenger',
  instagram: 'Instagram',
  whatsapp: 'WhatsApp',
};
export const APP_LABEL: Record<App, string> = {
  messenger: 'Messenger',
  instagram: 'Instagram',
  whatsapp: 'WhatsApp',
};
export const SOURCE_LABEL: Record<SourceKind, string> = {
  facebook: 'Facebook',
  instagram: 'Instagram',
  messenger_e2ee: 'Encrypted Messenger',
  whatsapp: 'WhatsApp',
};
/** Which export adds a missing feature, as a phrase. */
export function needsPhrase(needs: SourceKind[]): string {
  const names = needs.map((s) =>
    s === 'messenger_e2ee' ? 'the encrypted Messenger download' : `a ${SOURCE_LABEL[s]} export`,
  );
  if (names.length <= 1) return names[0] ?? 'another export';
  return `${names.slice(0, -1).join(', ')} or ${names[names.length - 1]}`;
}
