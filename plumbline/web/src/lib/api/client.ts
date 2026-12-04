import createClient from 'openapi-fetch';
import type { components, paths } from './schema';

export type Schemas = components['schemas'];
export type Problem = Schemas['Problem'];
export type Stat = Schemas['Stat'];
export type ExplainTrace = Schemas['ExplainTrace'];
export type ItemSummary = Schemas['ItemSummary'];
export type Item = Schemas['Item'];
export type Blueprint = Schemas['Blueprint'];
export type Domain = Schemas['Domain'];
export type FormSummary = Schemas['FormSummary'];
export type Form = Schemas['Form'];
export type Evaluation = Schemas['Evaluation'];
export type Violation = Schemas['Violation'];
export type SittingSummary = Schemas['SittingSummary'];
export type Sitting = Schemas['Sitting'];
export type Candidate = Schemas['Candidate'];
export type Attempt = Schemas['Attempt'];
export type DeliveryOverview = Schemas['DeliveryOverview'];
export type FormResults = Schemas['FormResults'];
export type ResultItem = Schemas['ResultItem'];
export type ResultItemDetail = Schemas['ResultItemDetail'];
export type ItemStatus = Schemas['ItemStatus'];
export type FlagCode = Schemas['FlagCode'];
export type OptionLabel = Schemas['OptionLabel'];
export type ItemSort = NonNullable<NonNullable<paths['/api/items']['get']['parameters']['query']>['sort']>;

/**
 * Contract paths already start with `/api`. VITE_API_BASE (default `/api`) names where that prefix lives,
 * e.g. `https://exams.example.org/api`; we strip the trailing `/api` to get the client base URL.
 */
const API_BASE: string = import.meta.env.VITE_API_BASE ?? '/api';
const baseUrl = API_BASE.replace(/\/api\/?$/, '');

export const api = createClient<paths>({ baseUrl, credentials: 'include' });

/** Listeners for 401 on staff endpoints (app shell sends the user to sign-in). */
type Handler = () => void;
const unauthorizedHandlers = new Set<Handler>();
export function onUnauthorized(h: Handler): () => void {
  unauthorizedHandlers.add(h);
  return () => unauthorizedHandlers.delete(h);
}
api.use({
  onResponse({ request, response }) {
    const path = new URL(request.url, location.href).pathname;
    if (response.status === 401 && !path.includes('/api/delivery') && !path.endsWith('/auth/login') && !path.endsWith('/auth/me')) {
      unauthorizedHandlers.forEach((h) => h());
    }
    return response;
  },
});

/** Normalised error for UI copy. `status` 0 = network failure / no response. */
export class ApiError extends Error {
  constructor(
    public status: number,
    public code: string,
    message: string,
    public problem?: Problem,
  ) {
    super(message);
  }
}

export function toApiError(error: unknown, response?: Response): ApiError {
  if (error instanceof ApiError) return error;
  const p = error as Partial<Problem> | undefined;
  if (p && typeof p === 'object' && 'code' in p) {
    return new ApiError(p.status ?? response?.status ?? 0, p.code ?? 'unknown', p.detail ?? p.title ?? 'Request failed', p as Problem);
  }
  if (error instanceof DOMException && error.name === 'AbortError') return new ApiError(0, 'aborted', 'Aborted');
  if (response) return new ApiError(response.status, 'http-' + response.status, response.statusText || 'Request failed');
  return new ApiError(0, 'network', 'The server did not respond.');
}

/**
 * Unwraps an openapi-fetch result: returns data or throws ApiError.
 * Network failures (fetch rejects) are normalised too.
 */
export async function unwrap<T>(p: Promise<{ data?: T; error?: unknown; response: Response }>): Promise<T> {
  let r: { data?: T; error?: unknown; response: Response };
  try {
    r = await p;
  } catch (e) {
    throw toApiError(e);
  }
  if (r.error !== undefined || !r.response.ok) throw toApiError(r.error, r.response);
  return r.data as T;
}

export function isAbort(e: unknown): boolean {
  return (e instanceof ApiError && e.code === 'aborted') || (e instanceof DOMException && e.name === 'AbortError');
}
