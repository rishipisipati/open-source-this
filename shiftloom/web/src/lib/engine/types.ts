/** Minutes since midnight. Days are 0 = Monday … 6 = Sunday. */
export type Minutes = number;
export type Day = 0 | 1 | 2 | 3 | 4 | 5 | 6;

export const DAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'] as const;
export const DAYS_LONG = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'] as const;
export const SLOT = 30; // minutes per planning interval

export interface Role {
  id: string;
  name: string;
  /** Transactions one person in this role can handle per 30-min slot. 0 = not volume driven. */
  perSlot: number;
  /** Minimum people in this role whenever the location is open. */
  min: number;
  color: string;
}

export interface Range {
  start: Minutes;
  end: Minutes;
}

export interface Employee {
  id: string;
  name: string;
  roles: string[];
  rate: number; // hourly wage
  maxHours: number;
  targetHours: number;
  /** One entry per day; null = unavailable all day. */
  availability: (Range | null)[];
}

export interface Shift {
  id: string;
  employeeId: string;
  roleId: string;
  day: Day;
  start: Minutes;
  end: Minutes;
  pinned?: boolean;
  /** Why the auto-scheduler chose this shift (absent for hand-made shifts). */
  reason?: string;
}

export interface DemandEvent {
  id: string;
  label: string;
  day: Day;
  start: Minutes;
  end: Minutes;
  liftPct: number;
}

export interface RuleSettings {
  minRestHours: number;
  minShiftHours: number;
  maxShiftHours: number;
  overtimeHours: number;
  breakAfterHours: number;
}

export interface Location {
  name: string;
  open: Minutes;
  close: Minutes;
  avgTicket: number;
  weeklyBudget: number;
}

export interface Publication {
  at: string;
  shifts: Shift[];
}

export interface WorkspaceDoc {
  schema: 1;
  weekStart: string; // ISO date of the Monday
  location: Location;
  roles: Role[];
  employees: Employee[];
  events: DemandEvent[];
  /** Per-day manual forecast adjustment, percent. */
  adjust: number[];
  rules: RuleSettings;
  shifts: Shift[];
  published: Publication | null;
}

export type Severity = 'error' | 'warn' | 'info';

export interface Violation {
  rule: string;
  severity: Severity;
  message: string;
  shiftIds: string[];
  employeeId?: string;
  day?: Day;
}
