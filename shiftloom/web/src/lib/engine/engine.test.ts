import { describe, expect, it } from 'vitest';
import { seedDoc, demandHistory, upcomingMonday } from './seed';
import { forecastWeek, requiredStaff } from './forecast';
import { autoSchedule } from './scheduler';
import { validate } from './rules';
import { coverage, coverageScore } from './coverage';

const doc = seedDoc();
const hist = demandHistory(doc.location.open, doc.location.close);
const fc = forecastWeek(hist, doc.location.open, doc.events, doc.adjust);
const req = requiredStaff(fc, doc.roles);

describe('forecast', () => {
  it('has a morning peak above the evening lull', () => {
    const mon = fc[0];
    expect(mon[4].mean).toBeGreaterThan(mon[mon.length - 2].mean * 2);
  });
  it('applies event lift to Saturday morning', () => {
    const s = (9 * 60 - doc.location.open) / 30;
    expect(fc[5][s].mean).toBeCloseTo(fc[5][s].base * 1.35, 5);
    expect(fc[5][s].eventLabel).toBe('Farmers market');
  });
  it('requires at least the role minimum everywhere', () => {
    for (const d of req) for (const [ri, r] of d.entries()) for (const n of r) expect(n).toBeGreaterThanOrEqual(doc.roles[ri].min);
  });
});

describe('scheduler', () => {
  const res = autoSchedule(doc, req);
  const out = { ...doc, shifts: res.shifts };
  it('produces a schedule with no hard-rule errors', () => {
    const errs = validate(out).filter((v) => v.severity === 'error');
    expect(errs).toEqual([]);
  });
  it('covers most required staffing', () => {
    const cov = coverage(res.shifts, doc.roles, doc.location.open, doc.location.close);
    expect(coverageScore(req, cov)).toBeGreaterThan(0.85);
  });
  it('respects rest and weekly limits', () => {
    const v = validate(out).filter((x) => x.rule === 'rest' || x.rule === 'max-hours');
    expect(v).toEqual([]);
  });
  it('keeps pinned shifts', () => {
    const pinned = { ...res.shifts[0], pinned: true };
    const again = autoSchedule({ ...doc, shifts: [pinned] }, req);
    expect(again.shifts.find((s) => s.id === pinned.id)).toBeTruthy();
  });
  it('explains every generated shift', () => {
    for (const s of res.added) expect(s.reason).toMatch(/Fills \d+ short half-hours/);
  });
});

describe('dates', () => {
  it('finds the next Monday', () => {
    expect(upcomingMonday(new Date(2026, 10, 12))).toBe('2026-11-16');
    expect(upcomingMonday(new Date(2026, 10, 16))).toBe('2026-11-23');
  });
});
