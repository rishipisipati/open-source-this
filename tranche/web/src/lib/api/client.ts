/**
 * Typed API client generated from the frozen contract (`npm run gen:api`).
 * No hand-written fetch types: every path, param and body comes from `schema.d.ts`.
 */
import createClient, { type Middleware } from 'openapi-fetch';
import type { components, paths } from './schema';

export type Schemas = components['schemas'];
export type Problem = Schemas['Problem'];
export type FieldError = Schemas['FieldError'];

export const API_BASE: string = (import.meta.env.VITE_API_BASE as string | undefined) ?? '/api';

/** Error carrying the RFC 9457 problem body (or a synthetic one for network failures). */
export class ApiError extends Error {
  readonly status: number;
  readonly problem: Problem | null;
  readonly requestId: string | null;
  readonly retryAfter: number | null;

  constructor(status: number, problem: Problem | null, requestId: string | null, retryAfter: number | null = null) {
    super(problem?.detail ?? problem?.title ?? (status === 0 ? 'Network error' : `HTTP ${status}`));
    this.status = status;
    this.problem = problem;
    this.requestId = requestId;
    this.retryAfter = retryAfter;
  }
  get code(): string {
    return this.problem?.code ?? (this.status === 0 ? 'network' : 'unknown');
  }
  get errors(): FieldError[] {
    return this.problem?.errors ?? [];
  }
}

type UnauthorizedHandler = () => void;
let onUnauthenticated: UnauthorizedHandler = () => {};
export function setUnauthenticatedHandler(fn: UnauthorizedHandler): void {
  onUnauthenticated = fn;
}

/* ------------------------------------------------------------ ledger version (If-Match) */

const ledgerVersions = new Map<string, number>();
/** Latest `ledgerVersion` seen for a company (from ETags and response bodies). */
export function ledgerVersion(companyId: string): number | undefined {
  return ledgerVersions.get(companyId);
}
export function noteLedgerVersion(companyId: string, v: number | undefined | null): void {
  if (typeof v === 'number') ledgerVersions.set(companyId, v);
}
export function ifMatchLedger(companyId: string): string {
  const v = ledgerVersions.get(companyId);
  return v === undefined ? '"0"' : `"${v}"`;
}

const LEDGER_ETAG_PATH = /\/companies\/([^/]+)(?:$|\/(?:transactions|grants|safes|share-classes|imports))/;

const middleware: Middleware = {
  onResponse({ request, response }) {
    const url = new URL(request.url, 'http://x');
    if (response.status === 401 && !url.pathname.includes('/auth/')) onUnauthenticated();
    const etag = response.headers.get('ETag');
    const m = LEDGER_ETAG_PATH.exec(url.pathname);
    if (etag && m && m[1] && /^"\d+"$/.test(etag) && !url.pathname.includes('/scenarios')) {
      ledgerVersions.set(m[1], Number(etag.slice(1, -1)));
    }
    return response;
  },
};

export const api = createClient<paths>({ baseUrl: API_BASE, credentials: 'include' });
api.use(middleware);

interface FetchResult<T> {
  data?: T;
  error?: unknown;
  response: Response;
}

function asProblem(e: unknown): Problem | null {
  if (e && typeof e === 'object' && 'code' in e && 'status' in e) return e as Problem;
  return null;
}

/** Await an openapi-fetch call; return data or throw ApiError. */
export async function unwrap<T>(p: Promise<FetchResult<T>>): Promise<T> {
  let res: FetchResult<T>;
  try {
    res = await p;
  } catch (e) {
    if (e instanceof DOMException && e.name === 'AbortError') throw e;
    throw new ApiError(0, null, null);
  }
  const { response } = res;
  if (!response.ok) {
    const problem = asProblem(res.error);
    const rid = response.headers.get('X-Request-Id') ?? problem?.requestId ?? null;
    const ra = Number(response.headers.get('Retry-After') ?? problem?.retryAfterSeconds ?? NaN);
    throw new ApiError(response.status, problem, rid, Number.isFinite(ra) ? ra : null);
  }
  return res.data as T;
}

/** Like unwrap but also returns the response (ETag, headers). */
export async function unwrapWithResponse<T>(p: Promise<FetchResult<T>>): Promise<{ data: T; response: Response }> {
  let res: FetchResult<T>;
  try {
    res = await p;
  } catch (e) {
    if (e instanceof DOMException && e.name === 'AbortError') throw e;
    throw new ApiError(0, null, null);
  }
  if (!res.response.ok) {
    const problem = asProblem(res.error);
    throw new ApiError(res.response.status, problem, res.response.headers.get('X-Request-Id') ?? problem?.requestId ?? null);
  }
  return { data: res.data as T, response: res.response };
}

export function newIdempotencyKey(): string {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) return crypto.randomUUID();
  return `k${Date.now().toString(36)}${Math.random().toString(36).slice(2, 10)}`;
}

/** Trigger a browser download of text content. */
export function downloadText(filename: string, text: string, mime = 'text/csv;charset=utf-8'): void {
  const blob = new Blob([text], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/** RFC 4180 CSV. */
export function toCsv(rows: (string | number | null | undefined)[][]): string {
  const esc = (v: string | number | null | undefined) => {
    const s = v === null || v === undefined ? '' : String(v);
    return /[",\r\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
  };
  return rows.map((r) => r.map(esc).join(',')).join('\r\n') + '\r\n';
}

/** Minimal RFC 4180 parser (for building the import "errors CSV" from the file the user picked). */
export function parseCsv(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = '';
  let q = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (q) {
      if (c === '"') {
        if (text[i + 1] === '"') {
          field += '"';
          i++;
        } else q = false;
      } else field += c;
    } else if (c === '"') q = true;
    else if (c === ',') {
      row.push(field);
      field = '';
    } else if (c === '\n' || c === '\r') {
      if (c === '\r' && text[i + 1] === '\n') i++;
      row.push(field);
      rows.push(row);
      row = [];
      field = '';
    } else field += c;
  }
  if (field !== '' || row.length > 0) {
    row.push(field);
    rows.push(row);
  }
  return rows;
}
