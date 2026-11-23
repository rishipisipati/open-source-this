import createClient, { type Middleware } from 'openapi-fetch';
import type { paths } from './schema';
import type { Problem } from './types';

export const API_BASE: string = import.meta.env.VITE_API_BASE ?? '/api';

/** Error thrown by `unwrap`; carries the problem+json body when the API sent one. */
export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly title: string;
  readonly detail: string;
  readonly requestId: string | null;
  constructor(status: number, problem: Partial<Problem> | null, fallback: string) {
    const detail = problem?.detail ?? problem?.title ?? fallback;
    super(detail);
    this.status = status;
    this.code = problem?.code ?? (status === 0 ? 'network' : 'unknown');
    this.title = problem?.title ?? fallback;
    this.detail = detail;
    this.requestId = problem?.request_id ?? null;
  }
}

export const NETWORK_MESSAGE = "Can't reach the Coffer server. Check that it is running.";

interface Hooks {
  viewAs: () => string | null;
  onUnauthenticated: () => void;
}
let hooks: Hooks = { viewAs: () => null, onUnauthenticated: () => {} };
export function configureApi(h: Hooks): void {
  hooks = h;
}

const middleware: Middleware = {
  onRequest({ request }) {
    const as = hooks.viewAs();
    if (as && request.method === 'GET') request.headers.set('X-View-As', as);
    return request;
  },
  onResponse({ request, response }) {
    const path = new URL(request.url, location.origin).pathname;
    if (response.status === 401 && !path.endsWith('/auth/login') && !path.endsWith('/meta')) {
      hooks.onUnauthenticated();
    }
    return response;
  },
};

export const api = createClient<paths>({ baseUrl: API_BASE, credentials: 'include' });
api.use(middleware);

type Result<T> = { data?: T; error?: unknown; response: Response };

/** Resolve an openapi-fetch call to its data or throw an ApiError (network failures included). */
export async function unwrap<T>(call: Promise<Result<T>>): Promise<T> {
  let res: Result<T>;
  try {
    res = await call;
  } catch (e) {
    if (e instanceof DOMException && e.name === 'AbortError') throw e;
    throw new ApiError(0, null, NETWORK_MESSAGE);
  }
  if (res.response.ok) return res.data as T;
  const body = res.error;
  const problem = body && typeof body === 'object' ? (body as Partial<Problem>) : null;
  const st = res.response.status;
  // A gateway error without a problem body means the API itself is unreachable (proxy in front of it).
  if (!problem?.code && st >= 502 && st <= 504) throw new ApiError(0, null, NETWORK_MESSAGE);
  throw new ApiError(st, problem, res.response.statusText || 'Request failed');
}

export function isAbort(e: unknown): boolean {
  return e instanceof DOMException && e.name === 'AbortError';
}

export function errorMessage(e: unknown): string {
  if (e instanceof ApiError) return e.detail;
  if (e instanceof Error) return e.message;
  return 'Something went wrong.';
}
