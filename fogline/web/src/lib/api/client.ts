import createClient, { type Middleware } from 'openapi-fetch';
import type { components, paths } from './schema';

export type S = components['schemas'];
export type Problem = S['Problem'];

/** API base from VITE_API_BASE; empty means same origin (nginx or the Vite proxy). */
export const API_BASE = String(import.meta.env.VITE_API_BASE ?? '').replace(/\/$/, '');

let onUnauthorized: () => void = () => {};
export function setUnauthorizedHandler(fn: () => void) {
  onUnauthorized = fn;
}

const authGuard: Middleware = {
  onResponse({ response, request }) {
    const url = new URL(request.url, location.href);
    if (response.status === 401 && !url.pathname.startsWith('/api/auth/')) onUnauthorized();
    return response;
  },
};

export const api = createClient<paths>({
  baseUrl: API_BASE,
  credentials: 'include',
  // The server's CSRF guard wants JSON on every mutating request, even bodiless ones.
  headers: { 'Content-Type': 'application/json' },
});
api.use(authGuard);

export class ApiError extends Error {
  status: number;
  problem: Problem | null;
  network: boolean;
  constructor(status: number, problem: Problem | null, network = false) {
    super(problem?.title ?? (network ? 'Network error' : `HTTP ${status}`));
    this.status = status;
    this.problem = problem;
    this.network = network;
  }
  fieldErrors(): Record<string, string> {
    const out: Record<string, string> = {};
    for (const e of this.problem?.errors ?? []) out[e.field] = e.message;
    return out;
  }
}

export function isAbort(e: unknown): boolean {
  return e instanceof DOMException && e.name === 'AbortError';
}

type Res<T> = { data?: T; error?: unknown; response: Response };

/** Await an openapi-fetch call and return its data, or throw ApiError. Aborts are rethrown as-is. */
export async function unwrap<T>(call: Promise<Res<T>>): Promise<T> {
  let res: Res<T>;
  try {
    res = await call;
  } catch (e) {
    if (isAbort(e)) throw e;
    throw new ApiError(0, null, true);
  }
  if (res.response.ok) return res.data as T;
  const err = res.error;
  const problem = err && typeof err === 'object' && 'title' in err ? (err as Problem) : null;
  // A proxy in front of a stopped API answers 502/503/504 with no problem body.
  const network = !problem && res.response.status >= 502 && res.response.status <= 504;
  throw new ApiError(res.response.status, problem, network);
}
