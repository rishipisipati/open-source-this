// Token-backed class lookups and glyph paths (full class names so Tailwind sees them).
import type { PlaceKind, Severity } from './api/types';

const pick = <T>(a: T[], i: number): T => a[((i % a.length) + a.length) % a.length] as T;

/** Member colour index is 1-based (1..6). */
export const memberBg = (i: number) =>
  pick(['bg-member-1', 'bg-member-2', 'bg-member-3', 'bg-member-4', 'bg-member-5', 'bg-member-6'], i - 1);
export const memberText = (i: number) =>
  pick(['text-member-1', 'text-member-2', 'text-member-3', 'text-member-4', 'text-member-5', 'text-member-6'], i - 1);
/** Members 1,3,5 round, 2,4,6 square (colour is never the only cue). */
export const memberShape = (i: number) => (i % 2 === 0 ? 'rounded-xs' : 'rounded-full');

/** Day index is 0-based. */
export const dayBg = (d: number) => pick(['bg-day-1', 'bg-day-2', 'bg-day-3', 'bg-day-4', 'bg-day-5', 'bg-day-6', 'bg-day-7'], d);
export const dayBorderL = (d: number) =>
  pick(['border-l-day-1', 'border-l-day-2', 'border-l-day-3', 'border-l-day-4', 'border-l-day-5', 'border-l-day-6', 'border-l-day-7'], d);
export const dayStroke = (d: number) =>
  pick(['stroke-day-1', 'stroke-day-2', 'stroke-day-3', 'stroke-day-4', 'stroke-day-5', 'stroke-day-6', 'stroke-day-7'], d);
export const dayFill = (d: number) =>
  pick(['fill-day-1', 'fill-day-2', 'fill-day-3', 'fill-day-4', 'fill-day-5', 'fill-day-6', 'fill-day-7'], d);

export const kindFill: Record<PlaceKind, string> = {
  stay: 'fill-kind-stay',
  sight: 'fill-kind-sight',
  food: 'fill-kind-food',
  activity: 'fill-kind-activity',
  night: 'fill-kind-night',
};
export const kindText: Record<PlaceKind, string> = {
  stay: 'text-kind-stay',
  sight: 'text-kind-sight',
  food: 'text-kind-food',
  activity: 'text-kind-activity',
  night: 'text-kind-night',
};
export const kindLabel: Record<PlaceKind, string> = { stay: 'Stay', sight: 'Sight', food: 'Food', activity: 'Activity', night: 'Night' };

/** 12x12 glyphs drawn with stroke="currentColor": stay house, sight eye, food fork, activity flag, night moon. */
export const kindGlyph: Record<PlaceKind, string> = {
  stay: 'M2 6.5 6 3l4 3.5V10H2z',
  sight: 'M1 6s2-3.5 5-3.5S11 6 11 6 9 9.5 6 9.5 1 6 1 6zM6 7.5a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3z',
  food: 'M4 1v4a1.5 1.5 0 0 0 3 0V1M5.5 5.5V11M9 1c-1 1-1 3 0 4.5V11',
  activity: 'M3 11V1.5M3 2h6l-1.5 2L9 6H3',
  night: 'M9.5 7.8A4 4 0 0 1 4.2 2.5 4 4 0 1 0 9.5 7.8z',
};

export const sevText: Record<Severity, string> = { error: 'text-sev-error', warn: 'text-sev-warn', info: 'text-sev-info' };
export const sevBg: Record<Severity, string> = { error: 'bg-sev-error', warn: 'bg-sev-warn', info: 'bg-sev-info' };
export const sevSoft: Record<Severity, string> = { error: 'bg-danger-soft', warn: 'bg-warn-soft', info: 'bg-info-soft' };
export const sevRank: Record<Severity, number> = { error: 0, warn: 1, info: 2 };
/** 16x16 severity icons (stroke). */
export const sevIcon: Record<Severity, string> = {
  error: 'M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM8 4.5v4M8 11v.5',
  warn: 'M8 2l6.5 11.5h-13zM8 6.5v3M8 11.5v.5',
  info: 'M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM8 7v4.5M8 4.5V5',
};
export const sevLabel: Record<Severity, string> = { error: 'Error', warn: 'Warning', info: 'Note' };
