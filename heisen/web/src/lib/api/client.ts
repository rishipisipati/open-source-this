import createClient, { type Middleware } from 'openapi-fetch';
import type { components, paths } from './schema';

export type S = components['schemas'];
export type Problem = S['Problem'];

/** Origin prefix for the API. Paths already carry /api/v1, so "" means same origin (dev/preview proxy). */
export const API_BASE: string = (import.meta.env.VITE_API_BASE as string | undefined) ?? '';

/** Raised for every non-2xx response or network failure; carries the problem+json request id. */
export class ApiError extends Error {
  readonly status: number;
  readonly requestId: string | null;
  readonly problem: Problem | null;
  readonly retryAfter: number | null;
  constructor(status: number, problem: Problem | null, requestId: string | null, retryAfter: number | null) {
    super(problem?.detail ?? problem?.title ?? (status === 0 ? 'Network error' : `HTTP ${status}`));
    this.status = status;
    this.problem = problem;
    this.requestId = problem?.request_id ?? requestId;
    this.retryAfter = retryAfter;
  }
  get isNetwork(): boolean {
    return this.status === 0;
  }
}

type UnauthorizedHandler = () => void;
let onUnauthorized: UnauthorizedHandler = () => {};
export function setUnauthorizedHandler(fn: UnauthorizedHandler): void {
  onUnauthorized = fn;
}

const authMiddleware: Middleware = {
  onResponse({ response, request }) {
    const url = new URL(request.url, location.origin);
    const isAuthProbe = url.pathname.endsWith('/auth/session') || url.pathname.endsWith('/me');
    if (response.status === 401 && !isAuthProbe) onUnauthorized();
    return response;
  },
};

export const api = createClient<paths>({ baseUrl: API_BASE, credentials: 'include' });
api.use(authMiddleware);

/** Unwrap an openapi-fetch result: return data or throw ApiError. Network failures become status 0. */
export async function unwrap<T>(p: Promise<{ data?: T; error?: unknown; response: Response }>): Promise<T> {
  let res: { data?: T; error?: unknown; response: Response };
  try {
    res = await p;
  } catch (e) {
    if (e instanceof DOMException && e.name === 'AbortError') throw e;
    throw new ApiError(0, null, null, null);
  }
  const { data, error, response } = res;
  if (!response.ok || error !== undefined) {
    const problem = isProblem(error) ? error : null;
    const ra = response.headers.get('Retry-After');
    throw new ApiError(
      response.status,
      problem,
      response.headers.get('X-Request-Id'),
      ra && /^\d+$/.test(ra) ? Number(ra) : null,
    );
  }
  return data as T;
}

function isProblem(x: unknown): x is Problem {
  return typeof x === 'object' && x !== null && 'status' in x && 'title' in x;
}

export function isAbort(e: unknown): boolean {
  return e instanceof DOMException && e.name === 'AbortError';
}
