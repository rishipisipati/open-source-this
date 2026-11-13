/**
 * Stale-while-revalidate data loading for screens. A resource re-runs when the reactive values
 * its key function reads change, and when `invalidate()` bumps a matching prefix after a write.
 */
import { untrack } from 'svelte';
import { ApiError } from '../api/client';

const cache = new Map<string, unknown>();
const versions = $state<{ n: number; prefixes: Record<string, number> }>({ n: 0, prefixes: {} });

/** Drop cached entries starting with any prefix and refetch live resources using them. */
export function invalidate(...prefixes: string[]): void {
  for (const key of [...cache.keys()]) {
    if (prefixes.some((p) => key.startsWith(p))) cache.delete(key);
  }
  for (const p of prefixes) versions.prefixes[p] = (versions.prefixes[p] ?? 0) + 1;
  versions.n++;
}

export function peek<T>(key: string): T | undefined {
  return cache.get(key) as T | undefined;
}
export function prime<T>(key: string, value: T): void {
  cache.set(key, value);
}

export interface Resource<T> {
  readonly data: T | undefined;
  readonly error: ApiError | null;
  readonly loading: boolean;
  /** True while refetching with data already shown. */
  readonly refreshing: boolean;
  /** Background refetch failed while showing older data. */
  readonly stale: boolean;
  readonly loadedAt: Date | null;
  reload(): void;
  set(value: T): void;
}

/**
 * @param key reactive key (e.g. `captable:${cid}:${asOf}`), or null to stay idle
 * @param fetcher performs the request for that key
 */
export function resource<T>(
  key: () => string | null,
  fetcher: (key: string) => Promise<T>,
  opts: { keepPrevious?: boolean } = {},
): Resource<T> {
  const s = $state({
    data: undefined as T | undefined,
    error: null as ApiError | null,
    loading: true,
    refreshing: false,
    stale: false,
    loadedAt: null as Date | null,
    tick: 0,
  });
  let token = 0;
  let lastKey: string | null = null;

  $effect(() => {
    const k = key();
    void s.tick;
    void versions.n;
    untrack(() => run(k));
  });

  function run(k: string | null): void {
    if (k === null) {
      s.loading = false;
      return;
    }
    const my = ++token;
    const keyChanged = lastKey !== k;
    lastKey = k;
    const cached = cache.get(k) as T | undefined;
    if (cached !== undefined) {
      s.data = cached;
      s.loading = false;
      s.refreshing = true;
    } else {
      if (keyChanged && !opts.keepPrevious) s.data = undefined;
      s.loading = s.data === undefined;
      s.refreshing = s.data !== undefined;
    }
    s.error = null;
    fetcher(k).then(
      (v) => {
        if (my !== token) return;
        cache.set(k, v);
        s.data = v;
        s.loading = false;
        s.refreshing = false;
        s.stale = false;
        s.loadedAt = new Date();
      },
      (e: unknown) => {
        if (my !== token) return;
        if (e instanceof DOMException && e.name === 'AbortError') return;
        const err = e instanceof ApiError ? e : new ApiError(0, null, null);
        s.loading = false;
        s.refreshing = false;
        if (s.data !== undefined && cached !== undefined) s.stale = true;
        else {
          s.error = err;
          s.data = undefined;
        }
      },
    );
  }

  return {
    get data() {
      return s.data;
    },
    get error() {
      return s.error;
    },
    get loading() {
      return s.loading;
    },
    get refreshing() {
      return s.refreshing;
    },
    get stale() {
      return s.stale;
    },
    get loadedAt() {
      return s.loadedAt;
    },
    reload() {
      const k = key();
      if (k) cache.delete(k);
      s.tick++;
    },
    set(value: T) {
      s.data = value;
      const k = key();
      if (k) cache.set(k, value);
    },
  };
}
