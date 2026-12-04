/**
 * A richer, deterministic data set used to override a few Prism responses (whose examples hold one
 * domain and one item) so builder layouts and drag-and-drop can be exercised. Shapes follow openapi.yaml.
 */
import type { components } from '../../src/lib/api/schema';
type S = components['schemas'];

export const domains: S['Domain'][] = [
  { id: 1, code: 'PRV', name: 'Provisioning', weight: 0.2, position: 1, prior_p: 0.64, prior_r_pb: 0.3 },
  { id: 2, code: 'NET', name: 'Networking', weight: 0.2, position: 2, prior_p: 0.62, prior_r_pb: 0.3 },
  { id: 3, code: 'SEC', name: 'Security & IAM', weight: 0.25, position: 3, prior_p: 0.62, prior_r_pb: 0.25 },
  { id: 4, code: 'MON', name: 'Monitoring & Incident Response', weight: 0.2, position: 4, prior_p: 0.66, prior_r_pb: 0.3 },
  { id: 5, code: 'CST', name: 'Cost & Governance', weight: 0.15, position: 5, prior_p: 0.6, prior_r_pb: 0.28 },
];

export const blueprint: S['Blueprint'] = {
  program_name: 'Certified Cloud Operations Associate',
  form_length: 60,
  default_cut_score: 42,
  target_p_min: 0.4,
  target_p_max: 0.85,
  kr20_target: 0.85,
  max_exposure: 500,
  min_n_for_stats: 30,
  levels: ['recall', 'application', 'analysis'],
  domains,
};

const stems = [
  'Which template property forces replacement of a running instance?',
  'A team needs identical stacks in three regions. What is the best approach?',
  'An autoscaling group fails to launch after a quota change. First check?',
  'Private subnets must reach the internet for patches only. Which design fits?',
  'Which route table entry sends traffic to a peered network?',
  'A health check passes but users see timeouts. Most likely cause?',
  'Which policy change grants least privilege for a read-only auditor?',
  'A service role is assumed from another account. What must exist?',
  'Keys must be rotated without downtime. Which approach works?',
  'Which log source proves who changed a security group rule?',
  'An alarm flaps around its threshold. Which setting reduces noise?',
  'First action when latency doubles after a deploy?',
  'Which tag policy blocks untagged resources at creation?',
  'A reserved capacity plan is underused. Which action helps most?',
];

function mk(id: number, domain: number, i: number, extra: Partial<S['ItemSummary']> = {}): S['ItemSummary'] {
  const p = 0.45 + ((id * 37) % 40) / 100;
  const r = 0.27 + ((id * 13) % 17) / 100;
  return {
    id,
    code: `PL-${String(id).padStart(4, '0')}`,
    domain_id: domain,
    level: (['recall', 'application', 'analysis'] as const)[id % 3],
    status: 'approved',
    stem_preview: stems[(id + i) % stems.length],
    p: Math.round(p * 100) / 100,
    r_pb: Math.round(r * 100) / 100,
    exposure: 120 + (id % 7) * 40,
    stats_estimated: id % 9 === 0,
    over_exposed: false,
    enemy_ids: [],
    ...extra,
  };
}

const counts = [12, 12, 14, 12, 10];
export const formItems: S['ItemSummary'][] = [];
counts.forEach((n, d) => {
  for (let i = 0; i < n; i++) formItems.push(mk(100 * (d + 1) + i + 1, d + 1, i));
});
// an enemy pair on the form
formItems.find((x) => x.id === 309)!.enemy_ids = [1107];
// PL-0310 and PL-0311 are enemies of each other on the form (violation shown in the mockup)
formItems.find((x) => x.id === 310)!.enemy_ids = [311];

export const bankItems: S['ItemSummary'][] = [
  mk(1204, 3, 1),
  mk(1212, 3, 2),
  mk(1107, 3, 3, { enemy_ids: [309] }),
  mk(1118, 2, 4),
  mk(1322, 4, 5),
  mk(1415, 5, 6, { over_exposed: true, exposure: 612 }),
  mk(1058, 1, 7),
  mk(1219, 3, 8),
  mk(1230, 3, 9),
  mk(1231, 3, 10),
  mk(1240, 3, 11),
  mk(1241, 2, 12),
];

export const form: S['Form'] = {
  id: 2,
  name: 'Form B',
  status: 'draft',
  length: 60,
  cut_score: 42,
  item_count: formItems.length,
  attempt_count: 0,
  version: 4,
  published_at: null,
  updated_at: new Date().toISOString(),
  items: formItems.map((item, i) => ({ position: i + 1, item })),
};
export const blankForm: S['Form'] = { ...form, id: 3, name: 'Form C', item_count: 0, items: [] };

export const forms: S['FormSummary'][] = [
  { id: 1, name: 'Form A', status: 'published', length: 60, cut_score: 42, item_count: 60, attempt_count: 812, version: 9, published_at: '2026-09-01T10:00:00Z', updated_at: '2026-09-01T10:00:00Z' },
  { ...form, items: undefined } as unknown as S['FormSummary'],
  { ...blankForm, items: undefined } as unknown as S['FormSummary'],
];

const trace = (key: string, label: string, result: number, sentence: string): S['ExplainTrace'] => ({
  key,
  label,
  formula: key === 'kr20' ? 'KR20 = k/(k-1) * (1 - Σ p_i q_i / SD²)' : `${key} = …`,
  inputs: [{ name: 'Items', value: 60, source: 'draft' }],
  steps: [`${label} = ${result}`],
  result,
  sentence,
  caveats: ['estimated: 14 of 60 items have no history'],
});

export const evaluation: S['Evaluation'] = {
  length: 60,
  item_count: 60,
  estimated_item_count: 14,
  publishable: false,
  blueprint: [
    { domain_id: 1, target_count: 12, actual_count: 12, target_share: 0.2, actual_share: 0.2, delta: 0 },
    { domain_id: 2, target_count: 12, actual_count: 12, target_share: 0.2, actual_share: 0.2, delta: 0 },
    { domain_id: 3, target_count: 15, actual_count: 14, target_share: 0.25, actual_share: 0.2333, delta: -1 },
    { domain_id: 4, target_count: 12, actual_count: 12, target_share: 0.2, actual_share: 0.2, delta: 0 },
    { domain_id: 5, target_count: 9, actual_count: 10, target_share: 0.15, actual_share: 0.1667, delta: 1 },
  ],
  difficulty: {
    bins: [0, 0, 1, 2, 3, 6, 12, 17, 13, 6].map((count, i) => ({ lo: i / 10, hi: (i + 1) / 10, count })),
    mean_p: 0.64,
    in_band_count: 51,
  },
  expected_mean: { value: 44.3, estimated: true, trace: trace('expected_mean', 'Expected mean', 44.3, 'A typical candidate is expected to answer 44.3 of 60.') },
  projected_sd: { value: 7.12, estimated: true, trace: trace('projected_sd', 'Projected SD', 7.12, 'Scores are projected to spread about 7 points.') },
  projected_kr20: { value: 0.87, estimated: true, trace: trace('kr20', 'Projected KR-20', 0.87, 'Projected reliability meets the 0.85 target.') },
  projected_pass_rate: { value: 0.71, estimated: true, trace: trace('pass_rate', 'Projected pass rate', 0.71, 'About 71% of candidates are projected to pass at 42.') },
  violations: [
    { code: 'enemy_pair', severity: 'blocking', message: 'PL-0310 and PL-0311 are enemies. Remove one.', item_ids: [310, 311] },
    { code: 'domain_quota', severity: 'warning', message: 'Security & IAM has 14 of 15 items. Add 1.', item_ids: [] },
    { code: 'domain_quota', severity: 'warning', message: 'Cost & Governance has 10 of 9 items. Remove 1.', item_ids: [] },
  ],
};
