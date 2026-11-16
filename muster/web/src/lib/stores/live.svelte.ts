import { api, call, streamUrl, type Schemas } from '../api/client';
import { metricLabel } from '../format';
import { prefs } from './prefs.svelte';

type Tile = Schemas['DeviceTile'];
export type StreamEvent = Schemas['StreamEvent'] | { type: 'poll'; seq: number };
export type Conn = 'connecting' | 'live' | 'polling' | 'offline';

const POLL_MS = 10_000;
const RECONNECT_MS = 15_000;
const MAX_PULSES = 8;
const EVENT_TYPES = ['hello', 'fleet.delta', 'alert.opened', 'alert.updated', 'run.result', 'rollout.progress', 'resync'];

/**
 * One SSE connection per tab. Holds the fleet snapshot (patched in place by deltas),
 * connection state and an event bus for the other screens. All health/status/summary
 * values come from the API; this store never derives them.
 */
class Live {
  devices = $state<Tile[]>([]);
  summary = $state<Schemas['FleetSummary'] | null>(null);
  tags = $state<string[]>([]);
  clients = $state<Schemas['Client'][]>([]);
  sampleInterval = $state(30);
  status = $state<'idle' | 'loading' | 'ready' | 'error'>('idle');
  conn = $state<Conn>('connecting');
  updatedAt = $state(0);
  /** device id -> change counter (drives the 320 ms flash) */
  changed = $state<Record<string, number>>({});
  /** device id -> pulse active */
  pulsing = $state<Record<string, boolean>>({});
  /** polite announcement for new critical alerts */
  announcement = $state('');

  private index = new Map<string, number>();
  private seq = 0;
  private es: EventSource | null = null;
  private pollTimer: ReturnType<typeof setInterval> | undefined;
  private reconnectTimer: ReturnType<typeof setTimeout> | undefined;
  private listeners = new Set<(e: StreamEvent) => void>();
  private pulseQueue: string[] = [];
  private activePulses = 0;
  private clientsAt = 0;
  private started = false;

  byId(id: string): Tile | undefined {
    const i = this.index.get(id);
    return i === undefined ? undefined : this.devices[i];
  }

  on(fn: (e: StreamEvent) => void) {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }

  start() {
    if (this.started) return;
    this.started = true;
    void this.loadClients(true);
    // deltas patch the snapshot, so open the stream once a base snapshot exists (or failed)
    void this.refresh().then(() => this.started && this.connect());
  }

  stop() {
    this.started = false;
    this.es?.close();
    this.es = null;
    clearInterval(this.pollTimer);
    clearTimeout(this.reconnectTimer);
    this.pollTimer = undefined;
    this.devices = [];
    this.summary = null;
    this.status = 'idle';
  }

  async refresh() {
    if (this.status !== 'ready') this.status = 'loading';
    try {
      const snap = await call(api.GET('/api/fleet'));
      this.applySnapshot(snap);
      this.status = 'ready';
      if (this.conn === 'offline') this.conn = 'polling';
      return true;
    } catch {
      if (this.status !== 'ready') this.status = 'error';
      if (this.conn !== 'live') this.conn = 'offline';
      return false;
    }
  }

  async loadClients(force = false) {
    const now = Date.now();
    if (!force && now - this.clientsAt < 10_000) return;
    this.clientsAt = now;
    try {
      const res = await call(api.GET('/api/clients'));
      this.clients = res.items;
    } catch {
      /* section headers fall back to names from the snapshot */
    }
  }

  private applySnapshot(snap: Schemas['FleetSnapshot']) {
    const prev = new Map(this.devices.map((d) => [d.id, d.open_alert_count]));
    const hadData = this.devices.length > 0;
    this.seq = snap.seq;
    this.sampleInterval = snap.sample_interval_seconds;
    this.summary = snap.summary;
    this.tags = snap.tags;
    this.devices = snap.devices;
    this.index = new Map(snap.devices.map((d, i) => [d.id, i]));
    this.updatedAt = Date.now();
    if (hadData) {
      // polling has no alert events: pulse tiles whose open alert count went up
      for (const d of snap.devices) {
        const before = prev.get(d.id);
        if (before !== undefined && d.open_alert_count > before) this.queuePulse(d.id);
      }
    }
  }

  private connect() {
    if (!this.started || typeof EventSource === 'undefined') {
      this.startPolling();
      return;
    }
    this.conn = this.conn === 'live' ? 'live' : 'connecting';
    const es = new EventSource(streamUrl(), { withCredentials: true });
    this.es = es;
    es.onopen = () => {
      this.conn = 'live';
      this.stopPolling();
    };
    es.onerror = () => {
      this.startPolling();
      if (es.readyState === EventSource.CLOSED) {
        es.close();
        if (this.es === es) this.es = null;
        clearTimeout(this.reconnectTimer);
        this.reconnectTimer = setTimeout(() => this.connect(), RECONNECT_MS);
      }
    };
    const handle = (ev: MessageEvent) => {
      try {
        this.dispatch(JSON.parse(ev.data) as Schemas['StreamEvent']);
      } catch {
        /* ignore malformed frame */
      }
    };
    for (const t of EVENT_TYPES) es.addEventListener(t, handle as EventListener);
    es.onmessage = handle;
  }

  private startPolling() {
    if (this.conn !== 'offline') this.conn = 'polling';
    if (this.pollTimer) return;
    this.pollTimer = setInterval(async () => {
      const ok = await this.refresh();
      this.conn = ok ? 'polling' : 'offline';
      if (ok) {
        void this.loadClients();
        this.emit({ type: 'poll', seq: this.seq });
      }
    }, POLL_MS);
  }

  private stopPolling() {
    clearInterval(this.pollTimer);
    this.pollTimer = undefined;
  }

  private emit(e: StreamEvent) {
    for (const fn of this.listeners) {
      try {
        fn(e);
      } catch (err) {
        console.error(err);
      }
    }
  }

  /** exposed for tests and the polling path */
  dispatch(e: Schemas['StreamEvent']) {
    switch (e.type) {
      case 'hello':
        this.sampleInterval = e.sample_interval_seconds;
        if (this.seq && e.seq !== this.seq) void this.refresh();
        break;
      case 'fleet.delta':
        this.seq = e.seq;
        this.summary = e.summary;
        for (const d of e.devices) {
          const i = this.index.get(d.id);
          if (i === undefined) {
            void this.refresh();
            continue;
          }
          Object.assign(this.devices[i], d);
          this.changed[d.id] = (this.changed[d.id] ?? 0) + 1;
        }
        this.updatedAt = Date.now();
        void this.loadClients();
        break;
      case 'alert.opened': {
        this.seq = e.seq;
        this.queuePulse(e.alert.device_id);
        if (e.alert.severity === 'critical') {
          const v = Math.round(e.alert.last_value);
          this.announcement = `New critical alert: ${e.alert.hostname}, ${metricLabel[e.alert.metric].toLowerCase()} ${v} percent`;
        }
        break;
      }
      case 'resync':
        void this.refresh();
        break;
      default:
        this.seq = e.seq;
    }
    this.emit(e);
  }

  private queuePulse(id: string) {
    if (this.pulsing[id] || this.pulseQueue.includes(id)) return;
    this.pulseQueue.push(id);
    this.drainPulses();
  }

  private drainPulses() {
    while (this.activePulses < MAX_PULSES && this.pulseQueue.length) {
      const id = this.pulseQueue.shift()!;
      this.activePulses++;
      this.pulsing[id] = true;
      // 3 x 1.6 s pulse; reduced motion keeps a static outline for 10 s instead
      const ms = prefs.reducedMotion ? 10_000 : 4_800;
      setTimeout(() => {
        delete this.pulsing[id];
        this.activePulses--;
        this.drainPulses();
      }, ms);
    }
  }
}

export const live = new Live();
