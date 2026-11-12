import type {
  ApiErrorBody,
  Message,
  Property,
  Reservation,
  Template,
  ThreadSummary,
} from './types';
import { toDay } from './dates';

export class ApiError extends Error {
  constructor(
    public status: number,
    public body: ApiErrorBody,
  ) {
    super(body.error);
  }
}

async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, {
    ...init,
    headers: { 'content-type': 'application/json', ...(init?.headers ?? {}) },
  });
  if (!res.ok) {
    let body: ApiErrorBody = { error: `Request failed (${res.status})` };
    try {
      body = await res.json();
    } catch {
      /* non-JSON error */
    }
    throw new ApiError(res.status, body);
  }
  if (res.status === 204) return undefined as T;
  return res.json();
}

export type View = 'calendar' | 'inbox' | 'sync';

export interface Toast {
  id: number;
  kind: 'ok' | 'error' | 'info';
  text: string;
  action?: { label: string; run: () => void };
}

class Store {
  view = $state<View>('calendar');
  loading = $state(true);
  loadError = $state<string | null>(null);
  today = $state(toDay(new Date().toISOString().slice(0, 10)));
  properties = $state<Property[]>([]);
  reservations = $state<Reservation[]>([]);
  templates = $state<Template[]>([]);
  threads = $state<ThreadSummary[]>([]);
  messages = $state<Record<string, Message[]>>({});
  toasts = $state<Toast[]>([]);
  /** Reservation the inbox should open. */
  activeThread = $state<string | null>(null);

  propertyById = $derived(new Map(this.properties.map((p) => [p.id, p])));
  reservationById = $derived(new Map(this.reservations.map((r) => [r.id, r])));
  unread = $derived(this.threads.reduce((n, t) => n + t.unread, 0));

  async load() {
    this.loading = true;
    this.loadError = null;
    try {
      const b = await api<{
        today: string;
        properties: Property[];
        reservations: Reservation[];
        templates: Template[];
        threads: ThreadSummary[];
      }>('/api/bootstrap');
      this.today = toDay(b.today);
      this.properties = b.properties;
      this.reservations = b.reservations;
      this.templates = b.templates;
      this.threads = b.threads;
    } catch (e) {
      this.loadError = e instanceof Error ? e.message : String(e);
    } finally {
      this.loading = false;
    }
  }

  toast(kind: Toast['kind'], text: string, action?: Toast['action']) {
    const id = Date.now() + Math.random();
    this.toasts.push({ id, kind, text, action });
    setTimeout(() => this.dismiss(id), action ? 7000 : 4200);
  }
  dismiss(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  /** Client-side overlap check mirroring the server's rule (same-day turnovers OK). */
  conflictFor(propertyId: string, start: number, end: number, exclude?: string) {
    return this.reservations.find(
      (r) =>
        r.id !== exclude &&
        r.property_id === propertyId &&
        toDay(r.start_date) < end &&
        start < toDay(r.end_date),
    );
  }

  async create(input: Partial<Reservation>) {
    const r = await api<Reservation>('/api/reservations', {
      method: 'POST',
      body: JSON.stringify(input),
    });
    this.reservations.push(r);
    return r;
  }

  /** Optimistic update; rolls back and rethrows on failure. */
  async update(id: string, patch: Partial<Reservation>) {
    const idx = this.reservations.findIndex((r) => r.id === id);
    if (idx < 0) return;
    const before = { ...this.reservations[idx] };
    this.reservations[idx] = { ...before, ...patch };
    try {
      const saved = await api<Reservation>(`/api/reservations/${id}`, {
        method: 'PATCH',
        body: JSON.stringify(patch),
      });
      const i = this.reservations.findIndex((r) => r.id === id);
      if (i >= 0) this.reservations[i] = saved;
      return saved;
    } catch (e) {
      const i = this.reservations.findIndex((r) => r.id === id);
      if (i >= 0) this.reservations[i] = before;
      throw e;
    }
  }

  async remove(id: string) {
    const r = this.reservationById.get(id);
    if (!r) return;
    this.reservations = this.reservations.filter((x) => x.id !== id);
    try {
      await api(`/api/reservations/${id}`, { method: 'DELETE' });
    } catch (e) {
      this.reservations.push(r);
      throw e;
    }
    this.threads = this.threads.filter((t) => t.reservation_id !== id);
    return r;
  }

  async loadMessages(id: string) {
    const list = await api<Message[]>(`/api/reservations/${id}/messages`);
    this.messages[id] = list;
    const t = this.threads.find((x) => x.reservation_id === id);
    if (t && t.unread > 0) {
      t.unread = 0;
      api(`/api/reservations/${id}/read`, { method: 'POST' }).catch(() => {});
    }
  }

  async send(id: string, body: string, direction: 'out' | 'note' = 'out') {
    const m = await api<Message>(`/api/reservations/${id}/messages`, {
      method: 'POST',
      body: JSON.stringify({ body, direction }),
    });
    (this.messages[id] ??= []).push(m);
    const t = this.threads.find((x) => x.reservation_id === id);
    if (t) {
      t.last_body = m.body;
      t.last_direction = m.direction;
      t.last_at = m.sent_at;
      t.count += 1;
    } else {
      this.threads.push({
        reservation_id: id,
        last_body: m.body,
        last_direction: m.direction,
        last_at: m.sent_at,
        unread: 0,
        count: 1,
      });
    }
    this.threads.sort((a, b) => b.last_at.localeCompare(a.last_at));
    return m;
  }

  async importIcal(propertyId: string, ics: string, channel: string) {
    const res = await api<{ imported: number; updated: number; conflicts: unknown[] }>(
      `/api/properties/${propertyId}/ical-import`,
      { method: 'POST', body: JSON.stringify({ ics, channel }) },
    );
    const b = await api<{ reservations: Reservation[] }>('/api/bootstrap');
    this.reservations = b.reservations;
    return res;
  }

  openThread(id: string) {
    this.activeThread = id;
    this.view = 'inbox';
  }
}

export const store = new Store();
