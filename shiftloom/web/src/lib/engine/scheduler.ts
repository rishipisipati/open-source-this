import { coverage } from './coverage';
import { fmt, fmtHours, uid } from './time';
import { DAYS, SLOT, type Day, type Employee, type Shift, type WorkspaceDoc } from './types';

export interface ScheduleScope {
  days?: number[];
  roleId?: string;
  /** Restrict to slots starting in [from, to) minutes. */
  from?: number;
  to?: number;
  /** Keep every existing shift (fill gaps) instead of only pinned ones. */
  keepAll?: boolean;
}

export interface ScheduleResult {
  shifts: Shift[];
  added: Shift[];
  unfilled: { day: number; roleId: string; start: number; end: number }[];
}

const DAY_MIN = 24 * 60;

/**
 * Greedy, explainable auto-scheduler.
 * Walks each day and role, finds the earliest under-staffed half-hour and
 * picks the employee + shift window that covers the most shortfall, with
 * small nudges toward people below their target hours and lower cost.
 * Hard constraints: role training, availability, weekly max, rest between
 * shifts, one shift per person per day.
 */
export function autoSchedule(doc: WorkspaceDoc, required: number[][][], scope: ScheduleScope = {}): ScheduleResult {
  const first = greedy(doc, required, scope);
  if (!first.unfilled.length || !first.added.length) return first;
  // Second pass: trim over-staffed edges off the shifts we just made, which
  // frees weekly hours, then let the greedy pass spend them on the gaps.
  const trimmed = trim(doc, required, first.shifts, new Set(first.added.map((s) => s.id)));
  const second = greedy({ ...doc, shifts: trimmed }, required, { ...scope, keepAll: true });
  const ids = new Set(doc.shifts.map((s) => s.id));
  const added = second.shifts.filter((s) => !ids.has(s.id));
  return second.unfilled.length <= first.unfilled.length ? { shifts: second.shifts, added, unfilled: second.unfilled } : first;
}

function trim(doc: WorkspaceDoc, required: number[][][], shifts: Shift[], mine: Set<string>): Shift[] {
  const { roles, location, rules } = doc;
  const out = shifts.map((s) => ({ ...s }));
  const minLen = Math.max(1, rules.minShiftHours) * 60;
  const cov = coverage(out, roles, location.open, location.close);
  for (const s of out) {
    if (!mine.has(s.id)) continue;
    const ri = roles.findIndex((r) => r.id === s.roleId);
    const surplus = (t: number) => {
      const i = (t - location.open) / SLOT;
      return cov[s.day][ri][i] > required[s.day][ri][i];
    };
    while (s.end - s.start > minLen && surplus(s.start)) {
      cov[s.day][ri][(s.start - location.open) / SLOT]--;
      s.start += SLOT;
    }
    while (s.end - s.start > minLen && surplus(s.end - SLOT)) {
      cov[s.day][ri][(s.end - SLOT - location.open) / SLOT]--;
      s.end -= SLOT;
    }
  }
  return out;
}

function greedy(doc: WorkspaceDoc, required: number[][][], scope: ScheduleScope): ScheduleResult {
  const { location, roles, employees, rules } = doc;
  const days = scope.days ?? [0, 1, 2, 3, 4, 5, 6];
  const kept = doc.shifts.filter((s) => scope.keepAll || s.pinned || !days.includes(s.day) || (scope.roleId && s.roleId !== scope.roleId));
  const shifts = [...kept];
  const added: Shift[] = [];
  const unfilled: ScheduleResult['unfilled'] = [];
  const hoursOf = (id: string) => shifts.filter((s) => s.employeeId === id).reduce((a, s) => a + (s.end - s.start) / 60, 0);
  const minLen = Math.max(1, rules.minShiftHours) * 60;
  const maxLen = Math.min(8, rules.maxShiftHours) * 60;
  const roleOrder = roles.filter((r) => !scope.roleId || r.id === scope.roleId);

  // Busiest days first, so scarce weekend hours aren't spent on quiet weekdays.
  const load = (d: number) => required[d].flat().reduce((a, b) => a + b, 0);
  const ordered = [...days].sort((a, b) => load(b) - load(a));
  for (const d of ordered) {
    for (const role of roleOrder) {
      const ri = roles.indexOf(role);
      const cov = coverage(shifts, roles, location.open, location.close)[d][ri];
      const need = required[d][ri];
      const deficit = need.map((n, s) => {
        const t = location.open + s * SLOT;
        const inScope = (scope.from === undefined || t >= scope.from) && (scope.to === undefined || t < scope.to);
        return inScope ? n - cov[s] : 0;
      });

      for (let guard = 0; guard < 60; guard++) {
        const s0 = deficit.findIndex((x) => x > 0);
        if (s0 < 0) break;
        const t0 = location.open + s0 * SLOT;
        let best: { e: Employee; start: number; end: number; score: number } | null = null;
        const passed: string[] = [];

        for (const e of employees) {
          if (!e.roles.includes(role.id)) continue;
          const first = e.name.split(' ')[0];
          const a = e.availability[d];
          if (!a) { passed.push(`${first} (off ${DAYS[d]})`); continue; }
          if (shifts.some((s) => s.employeeId === e.id && s.day === d)) { passed.push(`${first} (already on)`); continue; }
          const lo = Math.max(a.start, location.open);
          const hi = Math.min(a.end, location.close);
          if (lo > t0 || hi < t0 + SLOT) { passed.push(`${first} (available ${fmt(a.start)}–${fmt(a.end)})`); continue; }
          const have = hoursOf(e.id);
          if (have + minLen / 60 > e.maxHours) { passed.push(`${first} (at ${fmtHours(have)} of ${e.maxHours}h max)`); continue; }
          const prev = shifts.filter((s) => s.employeeId === e.id && s.day === d - 1).map((s) => s.end);
          const next = shifts.filter((s) => s.employeeId === e.id && s.day === d + 1).map((s) => s.start);
          let restBlocked = false;
          const startOpts = new Set([lo, t0 - 2 * SLOT, t0 - SLOT, t0].filter((x) => x >= lo && x <= t0));
          for (const st of startOpts) {
            for (let len = maxLen; len >= minLen; len -= SLOT) {
              const en = st + len;
              if (en > hi || have + len / 60 > e.maxHours) continue;
              if (prev.some((pe) => DAY_MIN - pe + st < rules.minRestHours * 60) || next.some((ns) => DAY_MIN - en + ns < rules.minRestHours * 60)) { restBlocked = true; continue; }
              let score = 0;
              for (let t = st; t < en; t += SLOT) {
                const s = (t - location.open) / SLOT;
                score += deficit[s] > 0 ? 1 : need[s] > 0 ? -0.35 : -0.6;
              }
              score += Math.max(0, e.targetHours - have) / 12; // fairness toward target hours
              score -= (e.rate * len) / 60 / 400; // gentle cost pressure
              if (role.id !== 'lead' && e.roles.includes('lead')) score -= 0.4; // save leads for lead coverage
              if (!best || score > best.score) best = { e, start: st, end: en, score };
            }
          }
          if (restBlocked && (!best || best.e !== e)) passed.push(`${first} (needs ${rules.minRestHours}h rest)`);
        }

        if (!best) {
          unfilled.push({ day: d, roleId: role.id, start: t0, end: t0 + SLOT });
          deficit[s0] = 0;
          continue;
        }
        const covered = [];
        for (let t = best.start; t < best.end; t += SLOT) {
          const s = (t - location.open) / SLOT;
          if (deficit[s] > 0) covered.push(s);
          deficit[s]--;
        }
        const have = hoursOf(best.e.id);
        const a = best.e.availability[d]!;
        const reason =
          `Fills ${covered.length} short half-hours of ${role.name.toLowerCase()} from ${fmt(t0)}. ` +
          `${best.e.name.split(' ')[0]} is available ${fmt(a.start)}–${fmt(a.end)}, had ${fmtHours(have)} of a ${best.e.targetHours}h target, $${best.e.rate.toFixed(2)}/h.` +
          (passed.length ? ` Passed over: ${passed.slice(0, 3).join(', ')}.` : '');
        const sh: Shift = { id: uid(), employeeId: best.e.id, roleId: role.id, day: d as Day, start: best.start, end: best.end, reason };
        shifts.push(sh);
        added.push(sh);
      }
    }
  }

  // merge adjacent unfilled half-hours for readable reporting
  const merged: ScheduleResult['unfilled'] = [];
  for (const u of unfilled.sort((a, b) => a.day - b.day || a.roleId.localeCompare(b.roleId) || a.start - b.start)) {
    const last = merged[merged.length - 1];
    if (last && last.day === u.day && last.roleId === u.roleId && last.end === u.start) last.end = u.end;
    else merged.push({ ...u });
  }
  return { shifts, added, unfilled: merged };
}
