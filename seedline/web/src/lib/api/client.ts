import createClient, { type Middleware } from 'openapi-fetch';
import type { components, paths } from './schema';

export type Schemas = components['schemas'];
export type Me = Schemas['Me'];
export type Rule = Schemas['Rule'];
export type Condition = Schemas['Condition'];
export type ConditionField = Schemas['ConditionField'];
export type ConditionOp = Schemas['ConditionOp'];
export type ConditionResult = Schemas['ConditionResult'];
export type RuleAction = Schemas['RuleAction'];
export type RuleSet = Schemas['RuleSet'];
export type ReplayResult = Schemas['ReplayResult'];
export type Flip = Schemas['Flip'];
export type SampleRequest = Schemas['SampleRequest'];
export type Explanation = Schemas['Explanation'];
export type Tier = Schemas['Tier'];
export type Stage = Schemas['Stage'];
export type CreatorRow = Schemas['CreatorRow'];
export type CreatorDetail = Schemas['CreatorDetail'];
export type Product = Schemas['Product'];
export type Campaign = Schemas['Campaign'];
export type CampaignInput = Schemas['CampaignInput'];
export type AudienceFilter = Schemas['AudienceFilter'];
export type OutboxMessage = Schemas['OutboxMessage'];
export type Overview = Schemas['Overview'];
export type Kpi = Schemas['Kpi'];
export type Problem = Schemas['Problem'];

const CONTRACT_PREFIX = '/api/v1';
const base = (import.meta.env.VITE_API_BASE || CONTRACT_PREFIX).replace(/\/+$/, '');

/** Error thrown by `call`. status 0 = the API could not be reached. */
export class ApiError extends Error {
  constructor(
    public status: number,
    public problem: Problem | null,
    message?: string,
  ) {
    super(message ?? problem?.detail ?? problem?.title ?? `HTTP ${status}`);
  }
  get code(): string {
    if (this.status === 0) return 'network';
    return this.problem?.type?.replace(/^urn:seedline:problem:/, '') ?? `http_${this.status}`;
  }
  /** True when the API itself is unreachable (fetch failed or the proxy answered 502/503/504). */
  get unreachable(): boolean {
    return this.status === 0 || this.status === 502 || this.status === 503 || this.status === 504;
  }
}

let onUnauthorized: (() => void) | null = null;
export function setUnauthorizedHandler(fn: () => void): void {
  onUnauthorized = fn;
}

// The contract's paths include /api/v1. If VITE_API_BASE is not ".../api/v1", rewrite the prefix.
const rewrite: Middleware = {
  onRequest({ request }) {
    if (base.endsWith(CONTRACT_PREFIX)) return undefined;
    const url = new URL(request.url);
    const idx = url.pathname.indexOf(CONTRACT_PREFIX);
    if (idx < 0) return undefined;
    const target = base + url.pathname.slice(idx + CONTRACT_PREFIX.length) + url.search;
    return new Request(new URL(target, window.location.href), request);
  },
  onResponse({ request, response }) {
    if (response.status === 401 && !request.url.includes('/auth/')) onUnauthorized?.();
    return undefined;
  },
};

export const api = createClient<paths>({
  baseUrl: base.endsWith(CONTRACT_PREFIX) ? base.slice(0, -CONTRACT_PREFIX.length) : '',
  credentials: 'include',
});
api.use(rewrite);

interface FetchResult<T> {
  data?: T;
  error?: unknown;
  response: Response;
}

/** Await an openapi-fetch call and return its data, or throw ApiError. */
export async function call<T>(p: Promise<FetchResult<T>>): Promise<T> {
  let res: FetchResult<T>;
  try {
    res = await p;
  } catch (e) {
    if (e instanceof DOMException && e.name === 'AbortError') throw e;
    throw new ApiError(0, null, "Can't reach the Seedline API. Check that the server is running.");
  }
  if (res.response.ok) return res.data as T;
  const problem = isProblem(res.error) ? res.error : null;
  throw new ApiError(res.response.status, problem);
}

function isProblem(x: unknown): x is Problem {
  return typeof x === 'object' && x !== null && 'status' in x && 'title' in x;
}

export function isAbort(e: unknown): boolean {
  return e instanceof DOMException && e.name === 'AbortError';
}
