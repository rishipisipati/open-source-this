import type { components } from '../api/schema';

type S = components['schemas'];

export type ExplainStep = S['ExplainStep'];
export type ExplainInput = S['ExplainInput'];
export type ExplainSource = S['ExplainSource'];
export type ExplainTrace = S['ExplainTrace'];
export type RoundResult = S['RoundResult'];
export type RoundInputs = S['RoundInputs'];
export type WaterfallTakes = S['WaterfallTakes'];

export type Group = 'founders' | 'employees_advisors' | 'investors' | 'other' | 'pool_available';

export interface EngineError {
  code: string;
  pointer: string;
  message: string;
  params?: Record<string, unknown>;
}

export type EngineOutcome<T> = { ok: true; value: T } | { ok: false; error: EngineError };

export const ENGINE_VERSION = '1.0.0-ts';
