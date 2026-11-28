// Lane identity (display only): index 0..3 = A..D, colours from tokens.css.
export const LETTERS = ['A', 'B', 'C', 'D'] as const;
export const LANE_BG = ['bg-lane-a text-lane-a-ink', 'bg-lane-b text-lane-b-ink', 'bg-lane-c text-lane-c-ink', 'bg-lane-d text-lane-d-ink'] as const;
export function letter(i: number): string {
  return LETTERS[i] ?? '?';
}
export const DIFFICULTY: Record<string, string> = { easy: 'Easy', medium: 'Medium', hard: 'Hard' };

/** localStorage helpers that never throw (private windows, blocked storage). */
export function load(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
export function save(key: string, v: string): void {
  try {
    localStorage.setItem(key, v);
  } catch {
    /* storage unavailable: preference lasts for this page only */
  }
}

/** Pips preference (Garage PipPicker; used by Ride when ?pips= is absent). */
export function savedPips(): number {
  const n = Number(load('gatecrash.pips'));
  return Number.isInteger(n) && n >= 1 && n <= 10 ? n : 5;
}
