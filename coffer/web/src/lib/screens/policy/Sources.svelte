<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, ApiError } from '../../api/client';
  import type { Source, Scan } from '../../api/types';
  import { Resource } from '../../resource.svelte';
  import { session } from '../../session.svelte';
  import { toasts } from '../../toast.svelte';
  import { num, relativeTime } from '../../format';
  import { onKeys } from '../../keys';
  import Button from '../../components/ui/Button.svelte';
  import ErrorState from '../../components/ui/ErrorState.svelte';
  import EmptyState from '../../components/ui/EmptyState.svelte';
  import Spinner from '../../components/ui/Spinner.svelte';

  const res = new Resource<Source[]>();
  const load = (quiet = false) => res.load(async (signal) => (await unwrap(api.GET('/sources', { signal }))).sources, { quiet });
  let starting = $state<Set<string>>(new Set());
  let polling: ReturnType<typeof setInterval> | null = null;
  const watching = new Set<string>();
  let tick = $state(Date.now());

  onMount(() => {
    void load().then(() => {
      for (const s of res.data ?? []) if (s.last_scan?.status === 'running') watch(s.id);
    });
    const t = setInterval(() => (tick = Date.now()), 30_000);
    return () => {
      clearInterval(t);
      if (polling) clearInterval(polling);
    };
  });

  function summary(s: Scan): string {
    return `${num(s.added)} added, ${num(s.changed)} changed, ${num(s.removed)} removed`;
  }

  function watch(id: string) {
    watching.add(id);
    if (polling) return;
    polling = setInterval(async () => {
      await load(true);
      for (const sid of [...watching]) {
        const s = res.data?.find((x) => x.id === sid);
        const scan = s?.last_scan;
        if (!scan || scan.status === 'running') continue;
        watching.delete(sid);
        if (scan.status === 'succeeded') toasts.show(`Scan finished: ${summary(scan)}`);
        else toasts.error(`Scan of ${s?.name ?? 'source'} failed. ${scan.error ?? ''}`);
      }
      if (watching.size === 0 && polling) {
        clearInterval(polling);
        polling = null;
      }
    }, 2000);
  }

  async function scan(s: Source) {
    if (reason) return;
    starting = new Set([...starting, s.id]);
    try {
      const sc = await unwrap(api.POST('/sources/{source_id}/scan', { params: { path: { source_id: s.id } } }));
      res.set((res.data ?? []).map((x) => (x.id === s.id ? { ...x, last_scan: sc } : x)));
      watch(s.id);
    } catch (e) {
      if (e instanceof ApiError && e.code === 'scan_in_progress') watch(s.id);
      else toasts.error(`Couldn't start the scan. ${e instanceof ApiError ? e.detail : ''}`);
    } finally {
      starting = new Set([...starting].filter((x) => x !== s.id));
    }
  }

  const reason = $derived(session.writeBlock ?? (session.isAdmin ? null : 'Only admins can scan sources'));

  // `s` scans the source whose card holds focus.
  onMount(() =>
    onKeys((e) => {
      if (e.key !== 's' || e.metaKey || e.ctrlKey || e.altKey) return false;
      const id = (document.activeElement as HTMLElement | null)?.closest<HTMLElement>('[data-source-id]')?.dataset.sourceId;
      const src = id ? res.data?.find((x) => x.id === id) : undefined;
      if (!src) return false;
      void scan(src);
      return true;
    }),
  );
</script>

<section aria-labelledby="sources-title" class="flex flex-col gap-3">
  <header>
    <h2 id="sources-title" class="font-display text-lg font-semibold text-ink">Sources</h2>
    <p class="text-sm text-muted">Coffer indexes these in place. Nothing is copied or moved.</p>
  </header>
  {#if res.status === 'error'}
    <ErrorState title="Couldn't load sources" error={res.error} onretry={() => load()} />
  {:else if res.status !== 'ready'}
    <div class="skeleton h-36 rounded-lg" aria-hidden="true"></div>
  {:else if !res.data?.length}
    <div class="rounded-lg border border-line bg-surface">
      <EmptyState icon="folder" title="No source connected" body="Point Coffer at a folder or S3 bucket. Nothing is copied or moved. Set COFFER_SOURCES and restart the API to add one." />
    </div>
  {:else}
    {#each res.data as s (s.id)}
      {@const sc = s.last_scan}
      {@const running = sc?.status === 'running' || starting.has(s.id)}
      <article
        class="flex flex-col gap-3 rounded-lg border border-line bg-surface p-4 focus-within:border-line-strong"
        aria-label="Source {s.name}"
        data-source-id={s.id}
      >
        <div class="flex items-start gap-3">
          <div class="min-w-0 flex-1">
            <h3 class="flex items-center gap-2 text-base font-semibold text-ink">
              {s.name}
              <span class="rounded-sm border border-line bg-sunken px-1.5 font-mono text-2xs font-normal text-muted uppercase">{s.kind}</span>
            </h3>
            {#if s.root}<p class="truncate font-mono text-xs text-muted" title={s.root}>{s.root}</p>{/if}
          </div>
          <Button icon={running ? undefined : 'refresh'} loading={running} disabledReason={reason} onclick={() => scan(s)} kbd="s">{running ? 'Scanning' : 'Scan now'}</Button>
        </div>
        <dl class="grid grid-cols-2 gap-3 text-sm">
          <div><dt class="text-xs text-muted">Files indexed</dt><dd class="font-mono text-base text-ink tabular">{num(s.files_indexed)}</dd></div>
          <div>
            <dt class="text-xs text-muted">Last scan</dt>
            <dd class="text-ink" aria-live="polite">
              {#if !sc}Never scanned
              {:else if sc.status === 'running'}<span class="inline-flex items-center gap-1.5"><Spinner /> Scanning: {summary(sc)} so far</span>
              {:else if sc.status === 'failed'}<span class="text-danger">Failed {relativeTime(sc.finished_at ?? sc.started_at, tick)}: {sc.error}</span>
              {:else}Scanned {relativeTime(sc.finished_at ?? sc.started_at, tick)}: {summary(sc)}{/if}
            </dd>
          </div>
        </dl>
      </article>
    {/each}
  {/if}
</section>
