// Assessment profile (C2) labels. The engine enforces the profile on the public evaluate
// endpoint; the UI only explains it.
import type { AssessmentProfile, ProfileFeature } from '../api/types';

export const FEATURES: { value: ProfileFeature; label: string }[] = [
  { value: 'regressions', label: 'Regressions' },
  { value: 'inequalities', label: 'Inequalities' },
  { value: 'implicit', label: 'Implicit curves' },
  { value: 'tables', label: 'Tables' },
  { value: 'points_of_interest', label: 'Points of interest' },
];

export const MODE_LABEL: Record<AssessmentProfile['mode'], string> = { view: 'View only', explore: 'Explore' };

export const DEFAULT_PROFILE: AssessmentProfile = { mode: 'view', disabled: [] };

/** Disabled features in display order. */
export function disabledLabels(p: AssessmentProfile): string[] {
  return FEATURES.filter((f) => p.disabled.includes(f.value)).map((f) => f.label);
}

/** "Explore · Regressions off · Points of interest off"; null when the profile is the plain default. */
export function profileSummary(p: AssessmentProfile | null | undefined): string | null {
  if (!p || (p.mode === 'view' && p.disabled.length === 0)) return null;
  return [MODE_LABEL[p.mode], ...disabledLabels(p).map((l) => `${l} off`)].join(' · ');
}
