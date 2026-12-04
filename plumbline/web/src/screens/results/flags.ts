import type { FlagCode } from '../../lib/api/client';

export const FLAGS: Record<FlagCode, { label: string; rule: string; tone: 'warning' | 'danger' }> = {
  too_hard: { label: 'Too hard', rule: 'p below 0.30', tone: 'warning' },
  too_easy: { label: 'Too easy', rule: 'p above 0.95', tone: 'warning' },
  weak: { label: 'Weak', rule: 'r_pb below 0.10', tone: 'warning' },
  negative: { label: 'Negative', rule: 'r_pb below 0, check the key', tone: 'danger' },
  dead_distractor: { label: 'Dead distractor', rule: 'a distractor chosen by under 2%', tone: 'warning' },
  possible_miskey: { label: 'Possible miskey', rule: 'a distractor with positive r_pb', tone: 'danger' },
};
