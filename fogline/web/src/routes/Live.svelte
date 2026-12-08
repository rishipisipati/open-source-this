<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, ApiError, API_BASE, type S } from '../lib/api/client';
  import { href } from '../lib/router.svelte';
  import { clock, int, dec1, teamName, kfmt } from '../lib/format';
  import { detail, numbers, range, key as momentKey, type Moment } from '../lib/moments';
  import { connection } from '../lib/stores/connection.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { typing, dialogOpen, plainKey } from '../lib/stores/shortcuts.svelte';
  import Button from '../lib/components/Button.svelte';
  import ConnectionChip from '../lib/components/ConnectionChip.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import LiveCurve from '../lib/components/LiveCurve.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import StatTile from '../lib/components/StatTile.svelte';
  import StateBlock from '../lib/components/StateBlock.svelte';

  type Live = S['LiveState'];
  let live = $state<Live | null>(null);
  let phase = $state<'loading' | 'ready' | 'error'>('loading');
  let lost = $state(false);
  let retryIn = $state(3);
  let fresh = $state(new Set<string>());
  let paused = $state(false);
  let frozen = $state<{ nw: number[]; lh: number[] } | null>(null);
  let starting = $state(false);

  let es: EventSource | null = null;
  let pollTimer: ReturnType<typeof setInterval> | null = null;
  let retryTimer: ReturnType<typeof setInterval> | null = null;
  let alive = true;

  function adopt(next: Live) {
    // Mark moments that weren't there before so they slide in once.
    if (live) {
      const seen = new Set(live.moments.map(momentKey));
      const add = next.moments.map(momentKey).filter((k) => !seen.has(k));
      if (add.length) fresh = new Set([...fresh, ...add]);
    }
    live = next;
    connection.set(next.connection);
  }

  async function refetch() {
    try {
      const next = await unwrap(api.GET('/api/live'));
      if (!alive) return;
      adopt(next);
      phase = 'ready';
      if (lost) {
        lost = false;
        stopRetry();
        openStream();
      }
    } catch (e) {
      if (!alive) return;
      if (e instanceof ApiError && e.status === 401) return;
      if (live) lost = true;
      else phase = 'error';
      startRetry();
    }
  }

  function startRetry() {
    stopPolling();
    closeStream();
    if (retryTimer) return;
    retryIn = 3;
    retryTimer = setInterval(() => {
      retryIn -= 1;
      if (retryIn <= 0) {
        stopRetry();
        void refetch();
      }
    }, 1000);
  }
  function stopRetry() {
    if (retryTimer) clearInterval(retryTimer);
    retryTimer = null;
  }
  function retryNow() {
    stopRetry();
    void refetch();
  }

  function startPolling() {
    if (pollTimer) return;
    pollTimer = setInterval(() => void refetch(), 2000);
  }
  function stopPolling() {
    if (pollTimer) clearInterval(pollTimer);
    pollTimer = null;
  }
  function closeStream() {
    es?.close();
    es = null;
  }

  function parse<T>(e: MessageEvent): T | null {
    try {
      return JSON.parse(e.data) as T;
    } catch {
      return null;
    }
  }

  function applyTick(tk: S['LiveTick']) {
    if (!live || !live.latest || !live.series) {
      void refetch();
      return;
    }
    const { lh_per_min, buyback_available, ...rest } = tk;
    live.latest = { ...live.latest, ...rest, buyback: { ...live.latest.buyback, available: buyback_available } };
    const s = live.series;
    const i = Math.round((tk.t - s.start_t) / s.step_s);
    if (i < 0) return;
    // Align to the series grid; repeat the last value across missed seconds (the API forward-fills too).
    while (s.net_worth.length < i) {
      s.net_worth.push(s.net_worth[s.net_worth.length - 1] ?? tk.net_worth);
      s.lh_per_min.push(s.lh_per_min[s.lh_per_min.length - 1] ?? lh_per_min);
    }
    s.net_worth[i] = tk.net_worth;
    s.lh_per_min[i] = lh_per_min;
  }

  function openStream() {
    if (typeof EventSource === 'undefined') {
      startPolling();
      return;
    }
    closeStream();
    const src = new EventSource(`${API_BASE}/api/live/stream`, { withCredentials: true });
    es = src;
    src.addEventListener('tick', (e) => {
      const tk = parse<S['LiveTick']>(e as MessageEvent);
      if (tk) applyTick(tk);
    });
    src.addEventListener('item', (e) => {
      const it = parse<S['ItemEvent']>(e as MessageEvent);
      if (it && live && !live.items.some((x) => x.name === it.name && x.t === it.t)) live.items = [...live.items, it];
    });
    src.addEventListener('moment', (e) => {
      const m = parse<Moment>(e as MessageEvent);
      if (!m || !live) return;
      const k = momentKey(m);
      const i = live.moments.findIndex((x) => momentKey(x) === k);
      if (i >= 0) live.moments[i] = m;
      else {
        live.moments = [...live.moments, m];
        fresh = new Set([...fresh, k]);
      }
    });
    src.addEventListener('connection', (e) => {
      const c = parse<S['Connection']>(e as MessageEvent);
      if (c && live) {
        live.connection = c;
        connection.set(c);
      }
    });
    src.addEventListener('match', () => void refetch());
    src.addEventListener('resync', () => void refetch());
    // No stream (stopped server, proxy without SSE, or the Prism mock): poll GET /api/live every 2 s.
    src.onerror = () => {
      closeStream();
      startPolling();
    };
  }

  onMount(() => {
    void refetch().then(() => {
      if (phase === 'ready' && !lost) openStream();
    });
    return () => {
      alive = false;
      closeStream();
      stopPolling();
      stopRetry();
    };
  });

  async function runSimulated() {
    starting = true;
    try {
      await unwrap(api.POST('/api/simulator/start', { body: { speed: 10 } }));
      toasts.show('success', 'Simulated match started at 10x');
      await refetch();
      if (!es) startPolling();
    } catch (e) {
      const p = e instanceof ApiError ? e.problem : null;
      toasts.show('error', p?.status === 409 ? (p.detail ?? p.title) : "Couldn't start the simulator. Try again.");
    } finally {
      starting = false;
    }
  }

  function togglePause() {
    paused = !paused;
    frozen = paused && live?.series ? { nw: [...live.series.net_worth], lh: [...live.series.lh_per_min] } : null;
  }

  function onKey(e: KeyboardEvent) {
    if (typing(e) || !plainKey(e) || dialogOpen()) return;
    if (e.key === 'r' && live?.series) {
      e.preventDefault();
      togglePause();
    }
  }

  const latest = $derived(live?.latest ?? null);
  const bench = $derived(live?.benchmark ?? null);
  const band = $derived(bench?.band ? { lo: bench.band.nw_p25, mid: bench.band.nw_median, hi: bench.band.nw_p75 } : null);
  const nwValues = $derived(frozen?.nw ?? live?.series?.net_worth ?? []);
  const lhValues = $derived(frozen?.lh ?? live?.series?.lh_per_min ?? []);
  const minute = $derived(latest ? Math.max(0, Math.floor(latest.t / 60)) : 0);
  const nwSummary = $derived.by(() => {
    if (!latest) return 'Net worth chart';
    let s = `Net worth ${int(latest.net_worth)} at ${clock(latest.t)}.`;
    const lo = band?.lo[minute];
    const hi = band?.hi[minute];
    if (lo != null && hi != null) s += ` Your band at this minute: ${int(lo)} to ${int(hi)}.`;
    return s;
  });
  const lhNow = $derived(lhValues.length ? lhValues[lhValues.length - 1] : null);
  const lhSummary = $derived(
    `LH per minute ${dec1(lhNow)}${bench?.lh_per_min_median != null ? `, your median ${dec1(bench.lh_per_min_median)}` : ''}.`,
  );
  const moments = $derived([...(live?.moments ?? [])].sort((a, b) => b.start_t - a.start_t));
  const items = $derived([...(live?.items ?? [])].sort((a, b) => a.t - b.t));
  const icon: Record<string, string> = {
    unspent_gold: 'coin',
    farm_stall: 'trends',
    death_no_buyback: 'skull',
    no_tp: 'clock',
    death_streak: 'skull',
    item_timing: 'clock',
    lh10: 'info',
  };
  const stripe = { warn: 'bg-warn', bad: 'bg-bad', info: 'bg-info' } as const;
  const tint = { warn: 'text-warn', bad: 'text-bad', info: 'text-info' } as const;

  const levelContext = $derived.by(() => {
    if (!latest) return '';
    if (!latest.alive) return `Dead, respawn in ${latest.respawn_seconds}s${latest.buyback.available ? ', buyback ready' : ''}`;
    return latest.buyback.available ? 'Alive, buyback ready' : 'Alive, no buyback';
  });
</script>

<svelte:window onkeydown={onKey} />

{#if phase === 'loading'}
  <header class="mb-5 flex flex-wrap items-center justify-between gap-3">
    <h1 class="text-2xl font-semibold">Live</h1>
    <ConnectionChip conn={null} connecting />
  </header>
  <Skeleton label="Loading live match">
    <div class="mb-5 grid grid-cols-2 gap-4 md:grid-cols-3 xl:grid-cols-6">
      {#each Array(6) as _, i (i)}<div class="skeleton h-28"></div>{/each}
    </div>
    <div class="grid gap-4 lg:grid-cols-2"><div class="skeleton h-64"></div><div class="skeleton h-64"></div></div>
  </Skeleton>
{:else if phase === 'error' && !live}
  <header class="mb-5 flex flex-wrap items-center justify-between gap-3">
    <h1 class="text-2xl font-semibold">Live</h1>
    <ConnectionChip conn={null} />
  </header>
  <StateBlock tone="error" title="Lost the live connection. Retrying in {retryIn}s.">
    {#snippet actions()}<Button variant="primary" icon="refresh" onclick={retryNow}>Retry now</Button>{/snippet}
  </StateBlock>
{:else if live && (live.status === 'idle' || !live.match)}
  <header class="mb-5 flex flex-wrap items-center justify-between gap-3">
    <h1 class="text-2xl font-semibold">Live</h1>
    <ConnectionChip conn={live.connection} />
  </header>
  <StateBlock mark title="Waiting for Dota…" body="Start a match with Fogline's config installed. Fogline will pick it up when the first packet arrives.">
    {#snippet actions()}
      <Button variant="primary" href={href('/setup')}>Open setup</Button>
      <Button icon="play" loading={starting} onclick={runSimulated}>Run simulated match</Button>
    {/snippet}
  </StateBlock>
{:else if live && live.match}
  <header class="mb-5 flex flex-wrap items-center justify-between gap-3">
    <div>
      <h1 class="text-2xl font-semibold">{live.match.hero.display_name}, {teamName(live.match.team)} side</h1>
      <p class="text-muted">{live.match.simulated ? 'Simulated match' : 'Current match'}{latest ? `, ${clock(latest.t)} game time` : ''}</p>
    </div>
    <ConnectionChip conn={live.connection} />
  </header>

  {#if live.status === 'ended' && live.ended}
    <div class="mb-5 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-line bg-surface-2 px-4 py-3" role="status">
      <p>Match ended. <span class="num">{clock(live.ended.duration_s)}</span>, {live.ended.result === 'unknown' ? 'no result' : live.ended.result}.</p>
      <Button variant="primary" size="sm" href={href(`/matches/${live.match.id}`)}>Open review</Button>
    </div>
  {/if}

  {#if lost}
    <div class="mb-5 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-bad bg-bad-bg px-4 py-3 text-bad" role="alert">
      <p class="flex items-center gap-2"><Icon name="alert" size={16} />Lost the live connection. Retrying in {retryIn}s.</p>
      <Button size="sm" onclick={retryNow}>Retry now</Button>
    </div>
  {/if}

  <div class="mb-5 grid grid-cols-2 gap-4 md:grid-cols-3 xl:grid-cols-6 {lost ? 'opacity-50' : ''}">
    {#if latest}
      <StatTile label="K / D / A" value="{latest.kills} / {latest.deaths} / {latest.assists}" />
      <StatTile label="LH / DN" value="{latest.last_hits} / {latest.denies}" />
      <StatTile label="GPM" value={int(latest.gpm)} />
      <StatTile label="XPM" value={int(latest.xpm)} />
      <StatTile label="Net worth" value={int(latest.net_worth)} />
      <StatTile label="Level" value={String(latest.level)} context={levelContext} />
    {:else}
      <p class="col-span-full text-sm text-muted">The match has started. Numbers show up with the first in-game packet.</p>
    {/if}
  </div>

  {#if live.series}
    <div class="mb-2 flex items-center justify-end gap-2 text-xs text-muted">
      {#if paused}<Icon name="pause" size={14} />Chart paused. Press r to follow.{:else}Press r to pause chart follow.{/if}
    </div>
    <div class="mb-5 grid gap-4 lg:grid-cols-2">
      <LiveCurve
        title="Net worth"
        subtitle={band ? 'vs your band on this hero' : bench ? `Band needs ${bench.required} games. You have ${bench.games}.` : undefined}
        summary={nwSummary}
        values={nwValues}
        startT={live.series.start_t}
        step={live.series.step_s}
        {band}
        color="var(--chart-1)"
        dim={lost}
        liveEdge={!paused && live.status === 'live'}
      />
      <LiveCurve
        title="LH / min"
        subtitle={bench?.lh_per_min_median != null ? `median ${dec1(bench.lh_per_min_median)}` : undefined}
        summary={lhSummary}
        values={lhValues}
        startT={live.series.start_t}
        step={live.series.step_s}
        median={bench?.lh_per_min_median ?? null}
        color="var(--chart-3)"
        yfmt={(v) => (v < 1000 ? String(v) : kfmt(v))}
        dim={lost}
        liveEdge={!paused && live.status === 'live'}
      />
    </div>
  {/if}

  <div class="grid gap-4 lg:grid-cols-[minmax(0,1fr)_minmax(0,380px)]">
    <section aria-labelledby="items-title" class="min-w-0 rounded-lg border border-line bg-surface p-4">
      <h2 id="items-title" class="mb-3 font-semibold">Items</h2>
      {#if items.length === 0}
        <p class="text-sm text-muted">No purchases yet.</p>
      {:else}
        <ol class="flex gap-3 overflow-x-auto pb-1">
          {#each items as it (it.name + it.t)}
            <li class="min-w-36 shrink-0 rounded-md border border-line bg-surface-2 px-3 py-2">
              <p class="truncate text-sm font-medium">{it.display_name}</p>
              <p class="num-mono text-sm text-muted">{clock(it.t)}</p>
              {#if it.delta_s !== null}
                <p class="num text-xs text-muted">
                  <span class={it.delta_s > 0 ? 'text-warn' : 'text-good'} aria-hidden="true">{it.delta_s > 0 ? '▲' : '▼'}</span>
                  vs your median: {clock(Math.abs(it.delta_s))} {it.delta_s > 0 ? 'late' : it.delta_s < 0 ? 'early' : 'on time'}
                </p>
              {/if}
            </li>
          {/each}
        </ol>
      {/if}
    </section>

    <section aria-labelledby="alerts-title" class="min-w-0 rounded-lg border border-line bg-surface p-4">
      <h2 id="alerts-title" class="mb-3 font-semibold">Moments</h2>
      <div role="log" aria-live="polite" aria-labelledby="alerts-title" class="flex max-h-[420px] flex-col gap-2 overflow-y-auto">
        {#each moments as m (momentKey(m))}
          <article class="relative overflow-hidden rounded-md border border-line bg-surface-2 py-2.5 pr-3 pl-4 {fresh.has(momentKey(m)) ? 'slide-in' : ''}">
            <span class="absolute inset-y-0 left-0 w-[3px] {stripe[m.severity]}" aria-hidden="true"></span>
            <div class="flex items-start gap-2">
              <span class="mt-0.5 {tint[m.severity]}"><Icon name={icon[m.kind] ?? 'info'} size={16} /></span>
              <div class="min-w-0">
                <p class="text-sm"><span class="font-semibold">{m.title}.</span> {detail(m)}</p>
                <p class="num mt-0.5 text-xs text-muted">
                  <span class="num-mono">{range(m)}</span>{m.open ? ', ongoing' : ''} · {numbers(m)}
                </p>
              </div>
            </div>
          </article>
        {:else}
          <p class="text-sm text-muted">No moments yet this game.</p>
        {/each}
      </div>
    </section>
  </div>
{/if}
