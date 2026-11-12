import { SLOT, type Role, type Shift } from './types';

/** cov[d][roleIndex][slot] = people scheduled in that role at the slot start. */
export function coverage(shifts: Shift[], roles: Role[], open: number, close: number): number[][][] {
  const slots = Math.round((close - open) / SLOT);
  const idx = new Map(roles.map((r, i) => [r.id, i]));
  const cov = Array.from({ length: 7 }, () => roles.map(() => new Array(slots).fill(0)));
  for (const sh of shifts) {
    const ri = idx.get(sh.roleId);
    if (ri === undefined) continue;
    for (let s = 0; s < slots; s++) {
      const t = open + s * SLOT;
      if (sh.start <= t && sh.end > t) cov[sh.day][ri][s]++;
    }
  }
  return cov;
}

export interface Gap {
  day: number;
  roleId: string;
  start: number;
  end: number;
  short: number; // worst shortfall in the window
}

/** Contiguous under-staffed windows per day and role. */
export function gaps(req: number[][][], cov: number[][][], roles: Role[], open: number): Gap[] {
  const out: Gap[] = [];
  for (let d = 0; d < 7; d++) {
    roles.forEach((role, ri) => {
      const r = req[d][ri];
      const c = cov[d][ri];
      let s = 0;
      while (s < r.length) {
        if (c[s] < r[s]) {
          const from = s;
          let short = 0;
          while (s < r.length && c[s] < r[s]) {
            short = Math.max(short, r[s] - c[s]);
            s++;
          }
          out.push({ day: d, roleId: role.id, start: open + from * SLOT, end: open + s * SLOT, short });
        } else s++;
      }
    });
  }
  return out;
}

/** Share of required person-slots that are filled, 0..1. */
export function coverageScore(req: number[][][], cov: number[][][]): number {
  let need = 0;
  let met = 0;
  for (let d = 0; d < req.length; d++)
    for (let r = 0; r < req[d].length; r++)
      for (let s = 0; s < req[d][r].length; s++) {
        need += req[d][r][s];
        met += Math.min(req[d][r][s], cov[d][r][s]);
      }
  return need ? met / need : 1;
}
