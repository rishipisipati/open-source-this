// Display helpers for Speedrun values the API returns (medals, titles, times, fluency).
// Nothing here decides a medal, time or level: it only formats what the server sent.
import type { FluencyCounts, FluencyLevel, Medal, Title } from '../api/types';

export const MEDAL_NAME: Record<NonNullable<Medal>, string> = { bronze: 'Bronze', silver: 'Silver', gold: 'Gold', diamond: 'Diamond' };
export const MEDALS: NonNullable<Medal>[] = ['diamond', 'gold', 'silver', 'bronze'];
export const medalName = (m: Medal | undefined) => (m ? MEDAL_NAME[m] : 'No medal');

export const TITLE: Record<Title, { name: string; how: string }> = {
  clean_run: { name: 'Clean Run', how: 'No misses on the whole course.' },
  blitz: { name: 'Blitz', how: 'Every gate answered in under 2 seconds.' },
  comeback: { name: 'Comeback', how: 'A personal best on your 3rd attempt or later.' },
};

export const FLUENCY: { key: FluencyLevel; label: string; meaning: string; stars: number }[] = [
  { key: 'new', label: 'New', meaning: 'not answered yet', stars: 0 },
  { key: 'learned', label: 'Learned', meaning: 'right once', stars: 1 },
  { key: 'fluent', label: 'Fluent', meaning: 'right and fast, twice', stars: 2 },
  { key: 'locked', label: 'Locked in', meaning: 'still fast 3 days later', stars: 3 },
];

export function fluencySummary(f: FluencyCounts): string {
  const total = f.new + f.learned + f.fluent + f.locked;
  return `${f.fluent + f.locked} of ${total} Fluent or better: ${f.new} New, ${f.learned} Learned, ${f.fluent} Fluent, ${f.locked} Locked in`;
}

/** m:ss.t (e.g. 2:58.4). */
export function runTime(ms: number | null | undefined): string {
  if (ms == null || !Number.isFinite(ms)) return '-';
  const t = Math.max(0, Math.floor(ms / 100));
  const m = Math.floor(t / 600);
  const s = Math.floor((t % 600) / 10);
  return `${m}:${String(s).padStart(2, '0')}.${t % 10}`;
}
/** m:ss for targets and PB labels. */
export function shortTime(ms: number | null | undefined): string {
  if (ms == null) return '-';
  const s = Math.round(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}
/** Seconds with one decimal, unsigned (0.8). */
export const secs = (ms: number) => (Math.abs(ms) / 1000).toFixed(1);
/** Signed delta chip text: "▼ -0.8 s" (ahead) / "▲ +1.2 s" (behind). */
export function deltaText(ms: number): string {
  return ms < 0 ? `▼ -${secs(ms)} s` : `▲ +${secs(ms)} s`;
}
/** Spoken time: "2 minutes 58 seconds". */
export function spokenTime(ms: number): string {
  const s = Math.round(ms / 1000);
  const m = Math.floor(s / 60);
  const r = s % 60;
  return `${m ? `${m} minute${m === 1 ? '' : 's'} ` : ''}${r} second${r === 1 ? '' : 's'}`;
}
export function gapText(ms: number): string {
  return `${Math.max(1, Math.round(ms / 1000))} s`;
}

/** Browser time zone for the streak (contract: send tz on POST /rides and GET /garage). */
export function tz(): string | undefined {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || undefined;
  } catch {
    return undefined;
  }
}
