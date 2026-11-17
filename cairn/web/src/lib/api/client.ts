import createClient, { type Middleware } from 'openapi-fetch';
import type { components, paths } from './schema';

export type Schemas = components['schemas'];
export type Problem = Schemas['Problem'];

/** Error thrown by `unwrap`; status 0 = network failure (server unreachable). */
export class ApiError extends Error {
  readonly status: number;
  readonly problem: Problem | null;
  constructor(status: number, problem: Problem | null, message?: string) {
    super(message ?? problem?.detail ?? problem?.title ?? `HTTP ${status}`);
    this.status = status;
    this.problem = problem;
  }
  /** The problem slug, e.g. "stale-submission". */
  get slug(): string | null {
    const t = this.problem?.type;
    return t?.startsWith('urn:cairn:problem:') ? t.slice('urn:cairn:problem:'.length) : null;
  }
  get fieldErrors(): Record<string, string[]> {
    return this.problem?.errors ?? {};
  }
}

let onUnauthenticated: (() => void) | null = null;
export function setUnauthenticatedHandler(fn: () => void): void {
  onUnauthenticated = fn;
}

const authMiddleware: Middleware = {
  onResponse({ request, response }) {
    if (response.status === 401 && !request.url.includes('/auth/login')) onUnauthenticated?.();
    return undefined;
  },
};

export const api = createClient<paths>({
  baseUrl: import.meta.env.VITE_API_BASE ?? '',
  credentials: 'include',
});
api.use(authMiddleware);

interface FetchResult<T> {
  data?: T;
  error?: unknown;
  response: Response;
}

/** Await an openapi-fetch call and return its data or throw an ApiError. */
export async function unwrap<T>(p: Promise<FetchResult<T>>): Promise<T> {
  let res: FetchResult<T>;
  try {
    res = await p;
  } catch (e) {
    if (e instanceof DOMException && e.name === 'AbortError') throw e;
    throw new ApiError(0, null, 'network');
  }
  if (res.response.ok) {
    return res.data as T;
  }
  const err = res.error;
  const problem = err && typeof err === 'object' && 'status' in err ? (err as Problem) : null;
  throw new ApiError(res.response.status, problem);
}

export function isAbort(e: unknown): boolean {
  return e instanceof DOMException && e.name === 'AbortError';
}
