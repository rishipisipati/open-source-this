import createClient, { type Middleware } from 'openapi-fetch';
import type { paths } from './schema';
import type { Problem } from './types';

// Typed client generated from handoff/arch/openapi.yaml (`npm run gen:api` -> schema.d.ts).
// Empty VITE_API_BASE = same origin (/api via the Vite proxy in dev, nginx/CloudFront in prod).
const base = (import.meta.env.VITE_API_BASE ?? '').replace(/\/$/, '');
export const API_BASE = base;

/** Called when any request (other than login/me) returns 401: the session expired.
 *  App.svelte installs a handler that redirects to /sign-in?next=<current path>. */
let onUnauthorized: () => void = () => {};
export function setUnauthorizedHandler(fn: () => void): void {
  onUnauthorized = fn;
}

const authMiddleware: Middleware = {
  onResponse({ request, response }) {
    if (response.status === 401 && !/\/api\/auth\/(login|me)$/.test(new URL(request.url).pathname)) {
      onUnauthorized();
    }
    return undefined;
  },
};

/** Absolute URL for API-served resources used in <img src> (thumbnails). */
export function apiUrl(path: string): string {
  return path.startsWith('/') ? base + path : path;
}

export const api = createClient<paths>({ baseUrl: base, credentials: 'include' });
api.use(authMiddleware);

/** Error thrown by `unwrap` so screens can show `{reason}` copy from the API's problem+json. */
export class ApiError extends Error {
  readonly status: number;
  readonly problem: Problem | null;
  /** Seconds from a Retry-After header (429 / 503), when present. */
  readonly retryAfter: number | null;
  constructor(status: number, problem: Problem | null, fallback: string, retryAfter: number | null = null) {
    super(problem?.detail || problem?.title || fallback);
    this.status = status;
    this.problem = problem;
    this.retryAfter = retryAfter;
  }
  fieldErrors(field: string): string[] {
    return this.problem?.errors?.[field] ?? [];
  }
}

export const NETWORK_MESSAGE = "Can't reach the server. Check your connection and retry.";

type Result<T> = { data?: T; error?: unknown; response: Response };

/** Turn an openapi-fetch result into data or a thrown ApiError. Network failures become status 0. */
export async function unwrap<T>(p: Promise<Result<T>>): Promise<T> {
  let r: Result<T>;
  try {
    r = await p;
  } catch {
    throw new ApiError(0, null, NETWORK_MESSAGE);
  }
  if (r.response.ok) return r.data as T;
  const err = r.error;
  const problem = err && typeof err === 'object' && 'status' in err ? (err as Problem) : null;
  const ra = Number(r.response.headers.get('Retry-After'));
  throw new ApiError(r.response.status, problem, `Request failed (${r.response.status}).`, Number.isFinite(ra) && ra > 0 ? ra : null);
}

export function reason(e: unknown): string {
  if (e instanceof ApiError) return e.message;
  if (e instanceof Error) return e.message;
  return 'Unknown error.';
}
