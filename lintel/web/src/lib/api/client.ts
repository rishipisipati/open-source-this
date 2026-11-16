import createClient, { type Middleware } from 'openapi-fetch';
import type { paths, components } from './schema';

export type S = components['schemas'];
export type Problem = S['Problem'];

const base = (import.meta.env.VITE_API_BASE as string | undefined) ?? '';

let onUnauthenticated: (() => void) | null = null;
export function setUnauthenticatedHandler(fn: () => void) {
  onUnauthenticated = fn;
}

const authMiddleware: Middleware = {
  onResponse({ request, response }) {
    if (response.status === 401 && !request.url.includes('/api/v1/auth/')) onUnauthenticated?.();
    return response;
  },
};

export const api = createClient<paths>({ baseUrl: base, credentials: 'include' });
api.use(authMiddleware);

/** Narrow an openapi-fetch error body to a Problem (or a synthetic one for network failures). */
export function asProblem(err: unknown, status = 0): Problem {
  if (err && typeof err === 'object' && 'status' in err && 'title' in err) return err as Problem;
  return { type: 'urn:lintel:problem:network', title: 'Network error', status };
}

export function problemCode(p: Problem | undefined | null): string {
  return p?.type?.replace('urn:lintel:problem:', '') ?? '';
}

export class ApiError extends Error {
  constructor(public problem: Problem) {
    super(problem.detail || problem.title);
  }
  get status() {
    return this.problem.status;
  }
  get code() {
    return problemCode(this.problem);
  }
}

/** Unwrap an openapi-fetch result: return data or throw ApiError. Network errors -> status 0. */
export async function unwrap<T>(p: Promise<{ data?: T; error?: unknown; response: Response }>): Promise<T> {
  let r;
  try {
    r = await p;
  } catch {
    throw new ApiError({ type: 'urn:lintel:problem:network', title: 'Network error', status: 0 });
  }
  if (r.error !== undefined || !r.response.ok) throw new ApiError(asProblem(r.error, r.response.status));
  return r.data as T;
}
