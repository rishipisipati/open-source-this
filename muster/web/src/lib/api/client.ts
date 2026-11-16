import createClient, { type Middleware } from 'openapi-fetch';
import type { components, paths } from './schema';

export type Schemas = components['schemas'];

/**
 * VITE_API_BASE is the URL prefix the API is mounted at (default "/api", same origin).
 * Contract paths already start with /api, so the fetch base is the part before it.
 * Example: VITE_API_BASE=https://muster.example.com/api
 */
const RAW_BASE = ((import.meta.env.VITE_API_BASE as string | undefined) ?? '/api').replace(/\/+$/, '');
export const API_BASE = RAW_BASE;
const FETCH_BASE = RAW_BASE.replace(/\/api$/, '');

export class ApiError extends Error {
  status: number;
  code: Schemas['Problem']['code'] | 'network';
  problem?: Schemas['Problem'];
  retryAfter?: number;
  constructor(status: number, problem: Partial<Schemas['Problem']> | undefined, retryAfter?: number) {
    super(problem?.detail ?? problem?.title ?? (status === 0 ? 'The API did not respond.' : `Request failed (${status})`));
    this.status = status;
    this.code = (problem?.code as Schemas['Problem']['code']) ?? (status === 0 ? 'network' : 'internal');
    this.problem = problem as Schemas['Problem'] | undefined;
    this.retryAfter = retryAfter;
  }
}

type Unauthorized = () => void;
let onUnauthorized: Unauthorized = () => {};
export function setUnauthorizedHandler(fn: Unauthorized) {
  onUnauthorized = fn;
}

const authMiddleware: Middleware = {
  onResponse({ request, response }) {
    if (response.status === 401 && !request.url.includes('/api/auth/')) onUnauthorized();
    return response;
  }
};

export const api = createClient<paths>({ baseUrl: FETCH_BASE, credentials: 'include' });
api.use(authMiddleware);

/** Unwraps an openapi-fetch result, throwing ApiError for problem responses and network failures. */
export async function call<T>(p: Promise<{ data?: T; error?: unknown; response: Response }>): Promise<T> {
  let res: { data?: T; error?: unknown; response: Response };
  try {
    res = await p;
  } catch (e) {
    if (e instanceof DOMException && e.name === 'AbortError') throw e;
    throw new ApiError(0, undefined);
  }
  if (!res.response.ok) {
    const ra = Number(res.response.headers.get('Retry-After') ?? '') || undefined;
    throw new ApiError(res.response.status, (res.error ?? undefined) as Partial<Schemas['Problem']> | undefined, ra);
  }
  return res.data as T;
}

export const streamUrl = () => `${API_BASE}/fleet/stream`;
