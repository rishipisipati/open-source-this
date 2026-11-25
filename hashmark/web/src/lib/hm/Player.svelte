<script lang="ts">
  // Player: <video> (Range-served) or the simulator canvas, one transport API (lib/transport).
  import type { Snippet } from 'svelte';
  import { onMount } from 'svelte';
  import type { Period } from '../api/types';
  import { Transport, RATES } from '../transport.svelte';
  import { SimFeed } from '../sim';
  import { drawPitch } from '../pitch';
  import { tc, spoken, periodName } from '../time';
  import ErrorState from '../components/ErrorState.svelte';
  import Skeleton from '../components/Skeleton.svelte';
  import Badge from '../components/Badge.svelte';

  let {
    transport,
    matchId,
    kind,
    durationMs,
    periods = [],
    home = 'Home',
    away = 'Away',
    controls = true,
    compact = false,
    overlay,
    onduration,
    onprev,
    onnext,
    onhelp,
  }: {
    transport: Transport;
    matchId: number;
    kind: 'video' | 'sim';
    durationMs: number | null;
    periods?: Period[];
    home?: string;
    away?: string;
    controls?: boolean;
    compact?: boolean;
    overlay?: Snippet;
    onduration?: (ms: number) => void;
    onprev?: () => void;
    onnext?: () => void;
    onhelp?: () => void;
  } = $props();

  const t = $derived(transport);
  let video: HTMLVideoElement | null = $state(null);
  let canvas: HTMLCanvasElement | null = $state(null);
  let videoState = $state<'loading' | 'ready' | 'error'>('loading');
  let simReady = $state(false);
  let simError = $state(false);
  let reload = $state(0);
  const feed = $derived(kind === 'sim' ? new SimFeed(matchId, durationMs) : null);
  const period = $derived(periods.find((p) => t.time >= p.start_ms && t.time <= p.end_ms)?.period ?? null);
  const src = $derived(`${(import.meta.env.VITE_API_BASE ?? '').replace(/\/$/, '')}/api/matches/${matchId}/video`);
  const loading = $derived(kind === 'video' ? videoState === 'loading' : !simReady && !simError);

  $effect(() => {
    if (durationMs != null) t.duration = durationMs;
  });
  $effect(() => {
    t.video = kind === 'video' ? video : null;
    return () => {
      t.video = null;
    };
  });
  onMount(() => t.attach());

  // Sim: redraw on every animation frame while mounted; fetch windows around the playhead.
  $effect(() => {
    const f = feed;
    const cv = canvas;
    void reload;
    if (!f || !cv) return;
    let raf = 0;
    let lastT = -1;
    let lastReady = false;
    let theme = document.documentElement.dataset.theme ?? '';
    const pose = { xy: new Float32Array(46), carrier: -1 };
    const frame = () => {
      raf = requestAnimationFrame(frame);
      const now = t.time;
      void f.ensure(now, t.effRate);
      const ready = f.ready(now);
      if (ready !== simReady) simReady = ready || simReady;
      simError = f.error && !ready;
      const th = document.documentElement.dataset.theme ?? '';
      if (now === lastT && ready === lastReady && th === theme && cv.width === Math.round(cv.clientWidth * devicePixelRatio)) return;
      lastT = now;
      lastReady = ready;
      theme = th;
      const p = ready ? f.pose(now, pose) : null;
      drawPitch(cv, ready ? p : simReady ? pose : null, !ready);
    };
    raf = requestAnimationFrame(frame);
    const mq = matchMedia('(prefers-color-scheme: dark)');
    const redraw = () => (lastT = -1);
    mq.addEventListener('change', redraw);
    return () => {
      cancelAnimationFrame(raf);
      mq.removeEventListener('change', redraw);
    };
  });

  function onmeta() {
    videoState = 'ready';
    if (!video) return;
    const ms = Math.round(video.duration * 1000);
    if (Number.isFinite(ms) && ms > 0) {
      t.duration = ms;
      if (durationMs == null || Math.abs(durationMs - ms) > 1000) onduration?.(ms);
    }
    video.currentTime = t.time / 1000;
  }
  function retry() {
    videoState = 'loading';
    simError = false;
    reload++;
    video?.load();
  }
  function scrubKey(e: KeyboardEvent) {
    const big = e.shiftKey ? 5000 : 1000;
    if (e.key === 'ArrowLeft') t.seek(t.time - big);
    else if (e.key === 'ArrowRight') t.seek(t.time + big);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
  let scrubEl: HTMLDivElement | null = $state(null);
  function scrubAt(e: PointerEvent) {
    if (!scrubEl || !t.duration) return;
    const r = scrubEl.getBoundingClientRect();
    t.seek(((e.clientX - r.left) / r.width) * t.duration);
  }
  const rateOpts = RATES.map((r) => ({ value: String(r), label: `${r}x` }));
</script>

<div class="flex min-h-0 flex-col gap-2">
  <div
    role="group"
    aria-label="Player"
    class="relative aspect-video w-full overflow-hidden rounded-md bg-black"
    aria-busy={loading ? 'true' : undefined}
  >
    {#if kind === 'video'}
      {#key reload}
        <video
          bind:this={video}
          {src}
          class="h-full w-full"
          preload="metadata"
          playsinline
          onloadedmetadata={onmeta}
          onerror={() => (videoState = 'error')}
          onended={() => t.pause()}
        ><track kind="captions" /></video>
      {/key}
      {#if videoState === 'loading'}
        <div class="absolute inset-0 grid place-items-center bg-surface-2">
          <div class="flex w-1/2 flex-col items-center gap-2"><Skeleton height={8} /><span class="text-ink-2">Loading footage...</span></div>
        </div>
      {:else if videoState === 'error'}
        <div class="absolute inset-0 grid place-items-center bg-surface p-6">
          <ErrorState compact message="This file can't be played. Check the format (MP4/H.264 plays everywhere) and try again." onretry={retry} />
        </div>
      {/if}
    {:else}
      <canvas bind:this={canvas} class="h-full w-full" aria-hidden="true"></canvas><span class="sr-only">Simulated match, top-down view</span>
      {#if simError}
        <div class="absolute inset-0 grid place-items-center bg-surface p-6">
          <ErrorState compact message="Couldn't load the simulator frames." onretry={retry} />
        </div>
      {:else if !simReady}
        <span class="absolute bottom-3 left-1/2 -translate-x-1/2 rounded-sm bg-black/60 px-2 py-1 text-xs text-white">Loading footage...</span>
      {/if}
    {/if}
    <span class="num absolute left-2 top-2 rounded-sm bg-black/60 px-2 {compact ? 'text-xs' : 'text-clock'} text-white" aria-hidden="true">{tc(t.time)}</span>
    {#if period}<span class="absolute right-2 top-2"><Badge>{periodName(period)}</Badge></span>{/if}
    {#if kind === 'sim' && !compact}
      <span class="absolute bottom-2 left-2 flex items-center gap-3 rounded-sm bg-black/60 px-2 py-1 text-xs text-white">
        <span class="flex items-center gap-1.5"><i class="u-swatch rounded-full bg-pitch-home"></i>{home}</span>
        <span class="flex items-center gap-1.5"><i class="u-swatch rounded-full border border-dashed border-white bg-pitch-away"></i>{away}</span>
      </span>
    {/if}
    {@render overlay?.()}
  </div>

  {#if controls}
    <div
      bind:this={scrubEl}
      role="slider"
      tabindex="0"
      aria-label="Scrub"
      aria-valuemin={0}
      aria-valuemax={t.duration}
      aria-valuenow={t.time}
      aria-valuetext={spoken(t.time)}
      class="relative h-2 cursor-pointer rounded-full bg-surface-3"
      onpointerdown={(e) => {
        (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
        scrubAt(e);
      }}
      onpointermove={(e) => {
        if (e.buttons) scrubAt(e);
      }}
      onkeydown={scrubKey}
    >
      <div class="absolute inset-y-0 left-0 rounded-full bg-accent" style="width: {t.duration ? (t.time / t.duration) * 100 : 0}%"></div>
    </div>
    <div role="toolbar" aria-label="Transport" class="flex h-11 items-center gap-1.5">
      {#if onprev}<button type="button" class="u-btn u-btn-secondary h-8 w-8" aria-label="Previous instance" title="Previous instance ([)" onclick={onprev}>|&lt;</button>{/if}
      <button type="button" class="u-btn u-btn-secondary h-8 w-8" aria-label="Back one frame" title="Back one frame (,)" onclick={() => t.step(-1)}>&lt;</button>
      <button
        type="button"
        class="u-btn u-btn-primary h-9 w-9"
        aria-label={t.playing ? 'Pause' : 'Play'}
        aria-pressed={t.playing}
        title="Play/pause (Space, K)"
        onclick={() => t.toggle()}
      >
        {#if t.playing}
          <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><rect x="2" y="1" width="3" height="10" fill="currentColor" /><rect x="7" y="1" width="3" height="10" fill="currentColor" /></svg>
        {:else}
          <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M2 1l9 5-9 5z" fill="currentColor" /></svg>
        {/if}
      </button>
      <button type="button" class="u-btn u-btn-secondary h-8 w-8" aria-label="Forward one frame" title="Forward one frame (.)" onclick={() => t.step(1)}>&gt;</button>
      {#if onnext}<button type="button" class="u-btn u-btn-secondary h-8 w-8" aria-label="Next instance" title="Next instance (])" onclick={onnext}>&gt;|</button>{/if}
      <label class="sr-only" for="rate-{matchId}">Speed</label>
      <select id="rate-{matchId}" class="u-input u-select h-8 w-[72px]" value={String(t.rate)} onchange={(e) => (t.rate = Number((e.currentTarget as HTMLSelectElement).value))}>
        {#each rateOpts as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
      </select>
      {#if t.shuttle !== 0}<span class="num text-xs text-accent-ink">{t.shuttle > 0 ? '' : '-'}{Math.abs(t.shuttle)}x</span>{/if}
      <span class="num ml-2 whitespace-nowrap text-sm">{tc(t.time)}{#if t.duration}<span class="text-ink-3"> / {tc(t.duration)}</span>{/if}</span>
      <div class="flex-1"></div>
      {#if kind === 'video' && !compact && video}
        <label class="flex items-center gap-1 text-xs text-ink-2">Volume
          <input type="range" min="0" max="1" step="0.05" class="w-20" oninput={(e) => video && (video.volume = Number((e.currentTarget as HTMLInputElement).value))} />
        </label>
      {/if}
      {#if !compact}
        <button type="button" class="u-btn u-btn-secondary h-8 px-3" aria-pressed={t.follow} onclick={() => (t.follow = !t.follow)}>Follow</button>
      {/if}
      {#if onhelp}<button type="button" class="u-btn u-btn-secondary h-8 w-8" aria-label="Keyboard shortcuts" title="Keyboard shortcuts (?)" onclick={onhelp}>?</button>{/if}
    </div>
  {/if}
</div>
