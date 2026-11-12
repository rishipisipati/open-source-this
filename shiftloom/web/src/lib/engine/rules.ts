import { DAYS } from './types';
import type { Employee, RuleSettings, Shift, Violation, WorkspaceDoc } from './types';
import { fmt, fmtHours } from './time';

const DAY_MIN = 24 * 60;

export function weeklyHours(shifts: Shift[], employeeId: string) {
  return shifts.filter((s) => s.employeeId === employeeId).reduce((a, s) => a + (s.end - s.start) / 60, 0);
}

export function laborCost(shifts: Shift[], employees: Employee[], rules: RuleSettings) {
  let cost = 0;
  for (const e of employees) {
    const hrs = weeklyHours(shifts, e.id);
    const ot = Math.max(0, hrs - rules.overtimeHours);
    cost += (hrs - ot) * e.rate + ot * e.rate * 1.5;
  }
  return cost;
}

/** Every rule check, in one pass. Pure: same doc in, same list out. */
export function validate(doc: WorkspaceDoc): Violation[] {
  const { shifts, employees, rules, roles, location } = doc;
  const out: Violation[] = [];
  const emp = new Map(employees.map((e) => [e.id, e]));
  const roleName = new Map(roles.map((r) => [r.id, r.name]));

  for (const s of shifts) {
    const e = emp.get(s.employeeId);
    if (!e) continue;
    const len = (s.end - s.start) / 60;
    const who = e.name.split(' ')[0];
    if (!e.roles.includes(s.roleId))
      out.push({ rule: 'role', severity: 'error', shiftIds: [s.id], employeeId: e.id, day: s.day, message: `${who} isn't trained as ${roleName.get(s.roleId) ?? s.roleId}.` });
    const a = e.availability[s.day];
    if (!a) out.push({ rule: 'availability', severity: 'error', shiftIds: [s.id], employeeId: e.id, day: s.day, message: `${who} is unavailable on ${DAYS[s.day]}.` });
    else if (s.start < a.start || s.end > a.end)
      out.push({ rule: 'availability', severity: 'error', shiftIds: [s.id], employeeId: e.id, day: s.day, message: `${who} is only available ${fmt(a.start)}–${fmt(a.end)} on ${DAYS[s.day]}.` });
    if (s.start < location.open || s.end > location.close)
      out.push({ rule: 'hours', severity: 'warn', shiftIds: [s.id], employeeId: e.id, day: s.day, message: `Runs outside opening hours (${fmt(location.open)}–${fmt(location.close)}).` });
    if (len < rules.minShiftHours)
      out.push({ rule: 'short', severity: 'warn', shiftIds: [s.id], employeeId: e.id, day: s.day, message: `${fmtHours(len)} is under the ${rules.minShiftHours}h minimum shift.` });
    if (len > rules.maxShiftHours)
      out.push({ rule: 'long', severity: 'error', shiftIds: [s.id], employeeId: e.id, day: s.day, message: `${fmtHours(len)} is over the ${rules.maxShiftHours}h maximum shift.` });
    else if (len > rules.breakAfterHours)
      out.push({ rule: 'break', severity: 'info', shiftIds: [s.id], employeeId: e.id, day: s.day, message: `Over ${rules.breakAfterHours}h: schedule a 30-min meal break.` });
  }

  for (const e of employees) {
    const mine = shifts.filter((s) => s.employeeId === e.id).sort((a, b) => a.day * DAY_MIN + a.start - (b.day * DAY_MIN + b.start));
    const who = e.name.split(' ')[0];
    for (let i = 1; i < mine.length; i++) {
      const p = mine[i - 1];
      const c = mine[i];
      const gap = c.day * DAY_MIN + c.start - (p.day * DAY_MIN + p.end);
      if (gap < 0)
        out.push({ rule: 'overlap', severity: 'error', shiftIds: [p.id, c.id], employeeId: e.id, day: c.day, message: `${who} is double-booked on ${DAYS[c.day]}.` });
      else if (gap < rules.minRestHours * 60 && p.day !== c.day)
        out.push({ rule: 'rest', severity: 'warn', shiftIds: [p.id, c.id], employeeId: e.id, day: c.day, message: `Clopening: ${who} gets ${fmtHours(gap / 60)} rest before ${DAYS[c.day]} (min ${rules.minRestHours}h).` });
    }
    const hrs = mine.reduce((a, s) => a + (s.end - s.start) / 60, 0);
    if (hrs > e.maxHours)
      out.push({ rule: 'max-hours', severity: 'warn', shiftIds: mine.map((s) => s.id), employeeId: e.id, message: `${who} is at ${fmtHours(hrs)}, over their ${e.maxHours}h limit.` });
    if (hrs > rules.overtimeHours)
      out.push({ rule: 'overtime', severity: 'warn', shiftIds: mine.map((s) => s.id), employeeId: e.id, message: `${who} hits overtime: ${fmtHours(hrs - rules.overtimeHours)} at 1.5×.` });
  }

  if (doc.published) {
    const before = new Map(doc.published.shifts.map((s) => [s.id, s]));
    for (const s of shifts) {
      const b = before.get(s.id);
      if (!b || b.start !== s.start || b.end !== s.end || b.day !== s.day || b.employeeId !== s.employeeId)
        out.push({ rule: 'changed', severity: 'info', shiftIds: [s.id], employeeId: s.employeeId, day: s.day, message: 'Changed since publishing; predictability pay may apply.' });
    }
  }
  return out;
}

export const RULE_LABELS: Record<string, string> = {
  role: 'Role training',
  availability: 'Availability',
  hours: 'Opening hours',
  short: 'Minimum shift length',
  long: 'Maximum shift length',
  break: 'Meal breaks',
  overlap: 'Double-booking',
  rest: 'Rest between shifts',
  'max-hours': 'Weekly hour limit',
  overtime: 'Overtime',
  changed: 'Post-publish changes'
};
