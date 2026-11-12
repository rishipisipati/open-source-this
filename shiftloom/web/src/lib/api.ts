import type { WorkspaceDoc } from './engine/types';

export const WORKSPACE_ID = 'default';
const base = `/api/workspaces/${WORKSPACE_ID}`;

export interface Remote {
  version: number;
  doc: WorkspaceDoc;
  updated_at: string;
}

export interface PublishResult {
  id: number;
  version: number;
  published_at: string;
  shift_count: number;
  feed_path: string;
}

async function json<T>(res: Response): Promise<T> {
  if (!res.ok) throw Object.assign(new Error(`${res.status}`), { status: res.status });
  return res.json() as Promise<T>;
}

export const api = {
  async health(): Promise<boolean> {
    try {
      const r = await fetch('/api/health', { signal: AbortSignal.timeout(1500) });
      return r.ok;
    } catch {
      return false;
    }
  },
  async load(): Promise<Remote | null> {
    const r = await fetch(base);
    if (r.status === 404) return null;
    return json<Remote>(r);
  },
  async save(doc: WorkspaceDoc, version: number): Promise<Remote> {
    return json<Remote>(
      await fetch(base, { method: 'PUT', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ version, doc }) })
    );
  },
  async publish(doc: WorkspaceDoc): Promise<PublishResult> {
    return json<PublishResult>(
      await fetch(`${base}/publish`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ doc }) })
    );
  },
  feedUrl(employeeId: string) {
    return `${location.origin}${base}/feeds/${encodeURIComponent(employeeId)}.ics`;
  }
};
