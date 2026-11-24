import type { DropInput, EvaluateRequest, Evaluation, Lane, Load, Severity } from '../../lib/api/types';
import { dur, gal, hm, int, micros4, perGal, signedMicros } from '../../lib/format';

export const PX_PER_HOUR = 56;
export const PX_PER_MIN = PX_PER_HOUR / 60;
export const LABEL_W = 168;
export const LANE_H = 104;
export const TRAY_CARD_MIN = 240; // default ghost duration (minutes) before the first evaluation returns

export const MIN = 60_000;

export function minutesBetween(a: string | number, b: string | number): number {
  const ta = typeof a === 'string' ? Date.parse(a) : a;
  const tb = typeof b === 'string' ? Date.parse(b) : b;
  return Math.round((tb - ta) / MIN);
}

export function iso(ms: number): string {
  return new Date(ms).toISOString().replace('.000Z', 'Z');
}

/** Duration of a load on the timeline: API end - start, else the latest evaluation, else a default. */
export function loadMinutes(l: Load, ev?: Evaluation | null): number {
  if (ev) return ev.trip.duration_minutes;
  if (l.start_at && l.end_at) return Math.max(15, minutesBetween(l.start_at, l.end_at));
  return TRAY_CARD_MIN;
}

/** Group the load's compartments by drop site, as the evaluate/patch contract expects. */
export function dropsOf(l: Load): DropInput[] {
  return l.drops.map((d) => {
    const comps = l.compartments.filter((c) => c.site_id === d.site.id).map((c) => ({ position: c.position, gallons: c.gallons }));
    return { site_id: d.site.id, compartments: comps.length ? comps : [{ position: d.seq, gallons: d.gallons }] };
  });
}

export function evalRequest(l: Load, truckId: number, startMs: number): EvaluateRequest {
  return {
    load_id: l.id,
    product_id: l.product.id,
    truck_id: truckId,
    start_at: iso(startMs),
    terminal_id: l.terminal.id,
    supplier_id: l.supplier.id,
    drops: dropsOf(l),
  };
}

export function capacityLabel(lane: Pick<Lane, 'truck'>): string {
  const cs = lane.truck.compartments;
  if (!cs.length) return 'no compartments';
  const first = cs[0]!.capacity_gal;
  if (cs.every((c) => c.capacity_gal === first)) return `${cs.length} × ${int(first)} gal`;
  return gal(cs.reduce((s, c) => s + c.capacity_gal, 0));
}

export function destLabel(l: Load): string {
  const [a, b] = l.drops;
  if (!a) return 'no drop';
  return b ? `${a.site.name} + ${b.site.name}` : a.site.name;
}

const RANK: Record<Severity, number> = { green: 0, amber: 1, red: 2 };
export function worst(...s: (Severity | null | undefined)[]): Severity {
  return s.reduce<Severity>((w, x) => (x && RANK[x] > RANK[w] ? x : w), 'green');
}

/**
 * Display band for a runout time on tray cards (the API gives the time, not a severity, for
 * unassigned loads). Mirrors the Inventory summary's "Runout < 12 h" cut; purely presentational.
 */
export function urgency(minutes: number | null): Severity {
  if (minutes == null) return 'green';
  if (minutes < 12 * 60) return 'red';
  if (minutes < 24 * 60) return 'amber';
  return 'green';
}

export interface Chip {
  key: 'runout' | 'ullage' | 'shift' | 'landed';
  label: string;
  text: string;
  severity: Severity;
}

/** Turn an evaluation into the four chips. Text only; every number is from the API. */
export function chips(ev: Evaluation): Chip[] {
  const drops = [...ev.drops].sort((a, b) => RANK[b.runout_severity] - RANK[a.runout_severity]);
  const d = drops[0];
  let runout = 'no drop';
  if (d) {
    if (d.runout_at == null || d.margin_minutes == null) runout = `arrives ${hm(d.arrival_at)}, no runout within 24 h`;
    else if (d.margin_minutes >= 0) runout = `arrives ${hm(d.arrival_at)}, ${dur(d.margin_minutes)} before runout`;
    else runout = `arrives ${hm(d.arrival_at)}, ${dur(-d.margin_minutes)} after runout`;
  }
  const over = ev.compartments.find((c) => c.over_by_gal > 0);
  const delivered = ev.drops.reduce((s, x) => s + x.delivered_gal, 0);
  const ullage = ev.drops.reduce((s, x) => s + x.ullage_at_arrival_gal, 0);
  const notFit = ev.drops.find((x) => !x.fits);
  const ullageText = over
    ? `Comp ${over.position} over by ${gal(over.over_by_gal)}`
    : notFit
      ? `does not fit: ${gal(notFit.delivered_gal)} into ${gal(notFit.ullage_at_arrival_gal)}`
      : `fits ${int(delivered)} of ${gal(ullage)}`;
  const delta = ev.landed.delta_vs_best_micros;
  return [
    { key: 'runout', label: 'Runout', text: runout, severity: worst(...ev.drops.map((x) => x.runout_severity)) },
    { key: 'ullage', label: 'Ullage', text: ullageText, severity: over ? 'red' : worst(...ev.drops.map((x) => x.fit_severity)) },
    { key: 'shift', label: 'Shift', text: `${dur(ev.shift.used_minutes)} of ${dur(ev.shift.limit_minutes)}`, severity: ev.shift.severity },
    {
      key: 'landed',
      label: 'Landed',
      text: `${perGal(ev.landed.landed_micros)}${delta !== 0 ? ` · ${signedMicros(delta)} vs best` : ' · best buy'}`,
      severity: ev.landed.severity,
    },
  ];
}

export function announcement(code: string, truck: string, startMs: number, ev: Evaluation | null, evError: boolean): string {
  const head = `Load ${code}, truck ${truck}, ${hm(new Date(startMs))}.`;
  if (evError) return `${head} Check unavailable.`;
  if (!ev) return head;
  const d = ev.drops[0];
  const parts = [head];
  if (d) {
    if (d.margin_minutes == null) parts.push(`Arrives ${hm(d.arrival_at)}, no runout within 24 hours.`);
    else parts.push(`Arrives ${hm(d.arrival_at)}, ${dur(Math.abs(d.margin_minutes))} ${d.margin_minutes >= 0 ? 'before' : 'after'} runout.`);
  }
  const over = ev.compartments.find((c) => c.over_by_gal > 0);
  parts.push(over ? `Compartment ${over.position} over by ${int(over.over_by_gal)} gallons.` : ev.drops.every((x) => x.fits) ? 'Fits.' : 'Does not fit.');
  parts.push(`Shift ${dur(ev.shift.used_minutes)}.`);
  parts.push(`Landed ${micros4(ev.landed.landed_micros)} dollars per gallon.`);
  const blocking = ev.issues.filter((i) => i.blocking);
  if (blocking.length) parts.push(`Blocked: ${blocking.map((i) => i.message).join(' ')}`);
  return parts.join(' ');
}
