// UI words for API enums. Display only: every value itself comes from the API.
import type {
  AuditAction,
  CaseStatus,
  CriterionStatus,
  DecisionAction,
  GroupRule,
  Recommendation,
  Role,
  Sex,
  Urgency,
} from './api/types';
import type { GlyphName } from './components/Glyph.svelte';

export type StatusTone = 'ok' | 'danger' | 'warn' | 'override';

export const CRITERION: Record<CriterionStatus, { label: string; glyph: GlyphName; tone: StatusTone }> = {
  met: { label: 'Met', glyph: 'check', tone: 'ok' },
  not_met: { label: 'Not met', glyph: 'cross', tone: 'danger' },
  not_found: { label: 'Not found', glyph: 'dashed', tone: 'warn' },
};

export const RECOMMENDATION: Record<Recommendation, { label: string; glyph: GlyphName; tone: StatusTone }> = {
  ready_to_approve: { label: 'Ready to approve', glyph: 'check', tone: 'ok' },
  needs_physician_review: { label: 'Needs review', glyph: 'alert', tone: 'warn' },
  missing_information: { label: 'Missing information', glyph: 'dashed', tone: 'warn' },
};

export const CASE_STATUS: Record<CaseStatus, string> = {
  open: 'Open',
  with_physician: 'With physician',
  waiting_on_info: 'Waiting on information',
  approved: 'Approved',
  denied: 'Denied',
};

export const URGENCY: Record<Urgency, string> = { standard: 'Standard', expedited: 'Expedited' };
export const SEX: Record<Sex, string> = { F: 'Female', M: 'Male', U: 'Not stated' };
export const ROLE: Record<Role, string> = { nurse: 'Nurse', physician: 'Physician', admin: 'Admin' };

export const ACTION: Record<DecisionAction, string> = {
  approve: 'Approve request',
  route_to_physician: 'Route to physician',
  request_info: 'Request information',
  deny: 'Deny request',
};
export const ACTION_DONE: Record<DecisionAction, string> = {
  approve: 'Request approved',
  route_to_physician: 'Sent to physician review',
  request_info: 'Information requested',
  deny: 'Request denied',
};
/** Past-tense verb for the decided banner ("Approved by ..."). */
export const ACTION_PAST: Record<DecisionAction, string> = {
  approve: 'Approved',
  deny: 'Denied',
  route_to_physician: 'Routed to physician',
  request_info: 'Information requested',
};

export const AUDIT_ACTION: Record<AuditAction, string> = {
  case_created: 'Created request',
  evidence_added: 'Added evidence',
  evidence_removed: 'Removed evidence',
  override_set: 'Overrode criterion',
  override_cleared: 'Cleared override',
  approved: 'Approved',
  denied: 'Denied',
  routed_to_physician: 'Routed to physician',
  info_requested: 'Requested information',
  policy_published: 'Published policy',
};

export const GROUP_RULE: Record<GroupRule, string> = {
  all_of: 'All of these',
  any_of: 'Any one of these',
  at_least: 'At least {n} of these',
};

export function groupRuleLabel(rule: GroupRule, n: number | null): string {
  return GROUP_RULE[rule].replace('{n}', String(n ?? 1));
}

/** Basis points -> "93.8%". */
export function bp(rate: number | null | undefined): string {
  if (rate == null) return 'Too few to rate';
  const v = rate / 100;
  return `${Number.isInteger(v) ? v : v.toFixed(1)}%`;
}
