// Timezone transition table from the browser's own Intl data (ADR §5). No tz database
// ships in the wasm. Output: flat [utcStartSeconds, offsetSeconds, ...], strictly increasing.

const FROM = Date.UTC(2004, 0, 1, 12) / 1000;
const TO = Date.UTC(2031, 0, 1, 12) / 1000;
const DAY = 86_400;

function offsetFn(tz: string): (utcSeconds: number) => number {
  const fmt = new Intl.DateTimeFormat('en-US', {
    timeZone: tz,
    hourCycle: 'h23',
    year: 'numeric',
    month: 'numeric',
    day: 'numeric',
    hour: 'numeric',
    minute: 'numeric',
    second: 'numeric',
  });
  return (t: number) => {
    const parts = fmt.formatToParts(new Date(t * 1000));
    const get = (type: Intl.DateTimeFormatPartTypes): number =>
      Number(parts.find((p) => p.type === type)?.value ?? 0);
    const local = Date.UTC(get('year'), get('month') - 1, get('day'), get('hour'), get('minute'), get('second')) / 1000;
    return Math.round((local - t) / 60) * 60;
  };
}

/** Returns null if the zone is unknown to this browser. */
export function tzTable(tz: string): Float64Array | null {
  let off: (t: number) => number;
  try {
    off = offsetFn(tz);
  } catch {
    return null;
  }
  const flat: number[] = [];
  let prev = off(FROM);
  flat.push(FROM - DAY, prev);
  for (let t = FROM + DAY; t <= TO; t += DAY) {
    const cur = off(t);
    if (cur === prev) continue;
    // Bisect the change to the minute.
    let lo = t - DAY;
    let hi = t;
    while (hi - lo > 60) {
      const mid = lo + Math.floor((hi - lo) / 120) * 60;
      if (off(mid) === prev) lo = mid;
      else hi = mid;
    }
    flat.push(hi, cur);
    prev = cur;
  }
  return new Float64Array(flat);
}
