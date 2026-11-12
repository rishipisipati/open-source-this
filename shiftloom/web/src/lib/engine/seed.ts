import { rng } from './time';
import type { Employee, Range, WorkspaceDoc } from './types';

const h = (x: number) => Math.round(x * 60);
const r = (a: number, b: number): Range => ({ start: h(a), end: h(b) });

const OPEN = h(6);
const CLOSE = h(21);

/** Next Monday on or after a date, as ISO yyyy-mm-dd. */
export function upcomingMonday(from = new Date()): string {
  const d = new Date(from.getFullYear(), from.getMonth(), from.getDate());
  const delta = (8 - d.getDay()) % 7 || 7;
  d.setDate(d.getDate() + delta);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

const employees: Employee[] = [
  { id: 'e1', name: 'Maya Okafor', roles: ['lead', 'bar'], rate: 24.5, maxHours: 40, targetHours: 36, availability: [r(6, 15), r(6, 15), r(6, 15), r(6, 15), r(6, 15), null, null] },
  { id: 'e2', name: 'Diego Ramírez', roles: ['lead', 'counter'], rate: 23, maxHours: 40, targetHours: 36, availability: [r(12, 21), r(12, 21), null, r(12, 21), r(12, 21), r(6, 21), r(6, 21)] },
  { id: 'e3', name: 'Priya Natarajan', roles: ['lead', 'bar', 'counter'], rate: 25, maxHours: 32, targetHours: 28, availability: [null, r(6, 21), r(6, 21), null, r(6, 21), r(6, 21), r(6, 21)] },
  { id: 'e4', name: 'Sam Whitfield', roles: ['bar'], rate: 18.5, maxHours: 32, targetHours: 28, availability: [r(6, 14), r(6, 14), r(6, 14), r(6, 14), null, r(6, 16), r(6, 16)] },
  { id: 'e5', name: 'Lena Fischer', roles: ['bar', 'counter'], rate: 19, maxHours: 36, targetHours: 30, availability: [r(10, 21), r(10, 21), r(10, 21), r(10, 21), r(10, 21), null, r(8, 21)] },
  { id: 'e6', name: 'Tomás Ortega', roles: ['bar'], rate: 18, maxHours: 24, targetHours: 20, availability: [r(13, 21), r(13, 21), r(14, 21), r(14, 21), r(14, 21), r(6, 21), r(6, 21)] },
  { id: 'e7', name: 'Aiko Tanaka', roles: ['counter'], rate: 17.5, maxHours: 30, targetHours: 24, availability: [r(6, 13), r(6, 13), r(6, 13), r(6, 13), r(6, 13), r(7, 15), null] },
  { id: 'e8', name: 'Noah Bennett', roles: ['counter', 'bar'], rate: 17.5, maxHours: 20, targetHours: 16, availability: [r(15, 21), r(15, 21), r(15, 21), r(15, 21), r(15, 21), r(9, 21), r(9, 21)] },
  { id: 'e9', name: 'Fatima Haddad', roles: ['counter'], rate: 18, maxHours: 32, targetHours: 26, availability: [r(9, 18), null, r(9, 18), r(9, 18), r(9, 18), r(6, 18), r(6, 18)] },
  { id: 'e10', name: 'Jonah Kim', roles: ['bar', 'counter'], rate: 18.5, maxHours: 28, targetHours: 22, availability: [r(6, 21), r(6, 21), null, null, r(6, 21), r(6, 21), r(6, 21)] },
  { id: 'e11', name: 'Rosa Delgado', roles: ['lead', 'counter'], rate: 23.5, maxHours: 40, targetHours: 32, availability: [r(12, 21), r(12, 21), r(12, 21), r(12, 21), null, null, r(6, 21)] },
  { id: 'e12', name: 'Grace Liu', roles: ['bar'], rate: 18.5, maxHours: 30, targetHours: 24, availability: [r(6, 12), null, null, r(6, 12), r(6, 21), r(6, 21), r(6, 21)] },
  { id: 'e13', name: 'Omar Siddiqui', roles: ['counter', 'bar'], rate: 18, maxHours: 32, targetHours: 26, availability: [r(14, 21), r(14, 21), r(6, 21), r(6, 21), r(14, 21), r(6, 21), r(6, 21)] }
];

export function seedDoc(): WorkspaceDoc {
  return {
    schema: 1,
    weekStart: upcomingMonday(),
    location: { name: 'Juniper St. Bakehouse', open: OPEN, close: CLOSE, avgTicket: 9.4, weeklyBudget: 11500 },
    roles: [
      { id: 'lead', name: 'Shift lead', perSlot: 0, min: 1, color: 'lead' },
      { id: 'bar', name: 'Barista', perSlot: 24, min: 1, color: 'bar' },
      { id: 'counter', name: 'Counter', perSlot: 36, min: 1, color: 'counter' }
    ],
    employees,
    events: [{ id: 'ev1', label: 'Farmers market', day: 5, start: h(8), end: h(13), liftPct: 35 }],
    adjust: [0, 0, 0, 0, 0, 0, 0],
    rules: { minRestHours: 10, minShiftHours: 3, maxShiftHours: 10, overtimeHours: 40, breakAfterHours: 6 },
    shifts: [],
    published: null
  };
}

export const HISTORY_WEEKS = 8;

/**
 * Synthetic point-of-sale history: transactions per 30-min slot for the past
 * 8 weeks (index 0 = most recent week). Deterministic, so the demo is stable.
 */
export function demandHistory(open: number, close: number): number[][][] {
  const slots = Math.round((close - open) / 30);
  const out: number[][][] = [];
  const rand = rng(20261116);
  for (let w = 0; w < HISTORY_WEEKS; w++) {
    const growth = 1 - w * 0.012; // business is growing slowly
    const week: number[][] = [];
    for (let d = 0; d < 7; d++) {
      const weekend = d >= 5;
      const dayScale = [0.92, 0.95, 1, 1.02, 1.12, 1.3, 1.18][d];
      const row: number[] = [];
      for (let s = 0; s < slots; s++) {
        const t = (open + s * 30 + 15) / 60; // hour of day, slot midpoint
        const morning = (weekend ? 34 : 48) * Math.exp(-((t - (weekend ? 9.5 : 8.1)) ** 2) / (weekend ? 2.6 : 0.9));
        const lunch = 30 * Math.exp(-((t - 12.6) ** 2) / 0.8);
        const afternoon = 16 * Math.exp(-((t - 15.6) ** 2) / 1.2);
        const base = 7 + morning + lunch + afternoon - Math.max(0, t - 18) * 2.2;
        const noise = 1 + (rand() - 0.5) * 0.24;
        row.push(Math.max(2, Math.round(base * dayScale * growth * noise)));
      }
      week.push(row);
    }
    out.push(week);
  }
  return out;
}
