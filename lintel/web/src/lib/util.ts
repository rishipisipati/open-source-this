import type { S } from './api/client';

export function uuid(): string {
  if (typeof crypto.randomUUID === 'function') return crypto.randomUUID();
  const b = crypto.getRandomValues(new Uint8Array(16));
  b[6] = (b[6] & 0x0f) | 0x40;
  b[8] = (b[8] & 0x3f) | 0x80;
  const h = [...b].map((x) => x.toString(16).padStart(2, '0')).join('');
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}

export function debounce<A extends unknown[]>(fn: (...a: A) => void, ms: number) {
  let t: ReturnType<typeof setTimeout> | undefined;
  const d = (...a: A) => {
    clearTimeout(t);
    t = setTimeout(() => fn(...a), ms);
  };
  d.cancel = () => clearTimeout(t);
  return d;
}

export function initials(name: string) {
  return name.split(/\s+/).filter(Boolean).slice(0, 2).map((s) => s[0]!.toUpperCase()).join('');
}

const rtf = new Intl.RelativeTimeFormat('en', { numeric: 'auto' });
export function relTime(iso: string | null | undefined): string {
  if (!iso) return 'Never';
  const diff = (new Date(iso).getTime() - Date.now()) / 1000;
  const abs = Math.abs(diff);
  if (abs < 45) return 'just now';
  if (abs < 3600) return rtf.format(Math.round(diff / 60), 'minute');
  if (abs < 86400) return rtf.format(Math.round(diff / 3600), 'hour');
  if (abs < 86400 * 30) return rtf.format(Math.round(diff / 86400), 'day');
  return fmtDate(iso);
}
export function fmtDate(iso: string) {
  return new Date(iso).toLocaleDateString('en', { year: 'numeric', month: 'short', day: 'numeric' });
}
export function fmtTime(iso: string) {
  return new Date(iso).toLocaleString('en', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
}
export function fmtHour(iso: string) {
  return new Date(iso).toLocaleTimeString('en', { hour: '2-digit', minute: '2-digit', hour12: false });
}

export const PLATFORMS: { value: S['Platform']; label: string }[] = [
  { value: 'windows', label: 'Windows' },
  { value: 'macos', label: 'macOS' },
  { value: 'linux', label: 'Linux' },
  { value: 'ios', label: 'iOS' },
  { value: 'android', label: 'Android' },
  { value: 'other', label: 'Other' },
];
export const platformLabel = (p: string) => PLATFORMS.find((x) => x.value === p)?.label ?? p;

export const COUNTRIES: { code: string; name: string }[] = [
  { code: 'US', name: 'United States' }, { code: 'DE', name: 'Germany' }, { code: 'FR', name: 'France' },
  { code: 'GB', name: 'United Kingdom' }, { code: 'NL', name: 'Netherlands' }, { code: 'ES', name: 'Spain' },
  { code: 'IT', name: 'Italy' }, { code: 'PL', name: 'Poland' }, { code: 'SE', name: 'Sweden' },
  { code: 'IE', name: 'Ireland' }, { code: 'CA', name: 'Canada' }, { code: 'BR', name: 'Brazil' },
  { code: 'IN', name: 'India' }, { code: 'JP', name: 'Japan' }, { code: 'AU', name: 'Australia' },
  { code: 'SG', name: 'Singapore' }, { code: 'NG', name: 'Nigeria' }, { code: 'ZA', name: 'South Africa' },
  { code: 'MX', name: 'Mexico' }, { code: 'CN', name: 'China' }, { code: 'RU', name: 'Russia' },
];
export const countryName = (c: string) => COUNTRIES.find((x) => x.code === c)?.name ?? c;

export const RISKS: S['Risk'][] = ['low', 'medium', 'high'];
export const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

export function actionLabel(a: Pick<S['Action'], 'type' | 'factor' | 'frequency' | 'hours'>): string {
  if (a.type === 'allow') return 'Allow';
  if (a.type === 'deny') return 'Deny';
  const f = a.factor === 'any' || !a.factor ? 'any factor' : a.factor;
  const freq = a.frequency === 'hours' ? `every ${a.hours ?? 1} hours` : 'every sign-in';
  return `MFA · ${f} ${freq}`;
}

export function isTyping(e: KeyboardEvent) {
  const t = e.target as HTMLElement | null;
  if (!t) return false;
  const tag = t.tagName;
  return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || t.isContentEditable;
}

export const REASON_TEXT: Record<S['DecisionReason'], string> = {
  rule: 'Matched a rule',
  default_rule: 'No rule matched; default rule applied',
  user_suspended: 'Person is suspended',
  not_assigned: 'App is not assigned to any of this person’s groups',
  factor_not_enrolled: 'MFA required but no matching factor is enrolled',
};

export function copyText(t: string) {
  return navigator.clipboard?.writeText(t).then(() => true, () => false) ?? Promise.resolve(false);
}
