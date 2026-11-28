<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, unwrap, ApiError, reason } from '../../lib/api/client';
  import type { RideStarted } from '../../lib/api/types';
  import { router, link } from '../../lib/router.svelte';
  import { routeParam } from '..';
  import { motion, type MotionMode } from '../../lib/stores/motion.svelte';
  import { RideScene, readPalette, webglAvailable } from '../../lib/ride/scene';
  import { DISPLAY_FONT } from '../../lib/ride/textures';
  import { RideGame } from '../../lib/ride/game.svelte';
  import { LETTERS, load, save, savedPips } from '../../lib/game/lanes';
  import Button from '../../lib/components/Button.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import ConfirmDialog from '../../lib/components/ConfirmDialog.svelte';
  import ErrorState from '../../lib/components/ErrorState.svelte';
  import Segmented from '../../lib/components/Segmented.svelte';
  import Spinner from '../../lib/components/Spinner.svelte';
  import Kbd from '../../lib/components/Kbd.svelte';
  import HealthHud from '../../lib/ride/hud/HealthHud.svelte';
  import ScoreHud from '../../lib/ride/hud/ScoreHud.svelte';
  import Speedometer from '../../lib/ride/hud/Speedometer.svelte';
  import QuestionCard from '../../lib/ride/hud/QuestionCard.svelte';
  import KeyHints from '../../lib/ride/hud/KeyHints.svelte';
  import { int } from '../../lib/format';

  type Status = 'loading' | 'ready' | 'error' | 'small' | 'nogl' | 'missing';

  const bankId = routeParam(router.path, 'bank');
  const pips = (() => {
    const n = Number(router.query.get('pips'));
    return Number.isInteger(n) && n >= 1 && n <= 10 ? n : savedPips();
  })();
  const e2e = router.query.get('e2e') === '1';
  const STEP = 1000 / 60;
  const HINT_KEY = 'gatecrash.hintsSeen';

  let canvas: HTMLCanvasElement | null = $state(null);
  let host: HTMLDivElement | null = $state(null);
  let status = $state<Status>('loading');
  let errorMsg = $state('');
  let game = $state<RideGame | null>(null);
  let paused = $state(false);
  let confirming = $state(false);
  let ending = $state(false);
  let polite = $state('');
  let assertive = $state('');
  let hintsSeen = $state(Number(load(HINT_KEY)) || 0);
  let resumeBtn: HTMLButtonElement | null = $state(null);
  let resultsBtn: HTMLButtonElement | null = $state(null);
  const coarse = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;

  let scene: RideScene | null = null;
  let raf = 0;
  let flip = false;

  const reduced = $derived(motion.reduced);
  const over = $derived(game?.phase === 'over');
  const showHints = $derived(hintsSeen < 3);

  function announce(text: string, loud = false) {
    flip = !flip;
    const t = text + (flip ? '​' : '');
    if (loud) assertive = t;
    else polite = t;
  }

  async function startRide() {
    if (bankId == null) {
      status = 'missing';
      return;
    }
    status = 'loading';
    game = null;
    paused = false;
    try {
      const r: RideStarted = await unwrap(api.POST('/api/rides', { body: { bank_id: bankId, pips } }));
      const g = new RideGame(r.ride, r.presentation, {
        answer: (rideId, body) => unwrap(api.POST('/api/rides/{ride_id}/answers', { params: { path: { ride_id: rideId } }, body })),
        quit: (rideId) => unwrap(api.POST('/api/rides/{ride_id}/quit', { params: { path: { ride_id: rideId } } })),
        announce,
        reduced: () => motion.reduced,
        onQuestionShown: () => {
          if (hintsSeen < 3) {
            hintsSeen++;
            save(HINT_KEY, String(hintsSeen));
          }
        },
      });
      g.scene = scene;
      game = g;
      status = 'ready';
    } catch (e) {
      if (e instanceof ApiError && e.status === 409 && (e.problem?.type ?? '').endsWith('bank-too-small')) status = 'small';
      else {
        errorMsg = e instanceof ApiError && e.status === 404 ? 'That bank no longer exists.' : reason(e);
        status = 'error';
      }
    }
  }

  function stepAll(dt: number) {
    if (!game || !scene) return;
    game.step(dt);
    scene.update(dt / 1000, { bikeZ: game.bikeZ, gateZ: game.gateZ, lane: game.lane, speed: game.speedKmh, boosting: game.boosting, reduced: motion.reduced, over: game.phase === 'over' });
  }

  function frame(now: number, last: number) {
    const dt = Math.min(50, now - last);
    const running = !!game && !paused && !confirming && status === 'ready';
    if (!e2e && running) stepAll(dt);
    else if (scene) scene.update(0, { bikeZ: game?.bikeZ ?? 0, lane: game?.lane ?? 1, speed: 0, boosting: false, reduced: motion.reduced, over: false });
    scene?.render();
    raf = requestAnimationFrame((t) => frame(t, now));
  }

  onMount(() => {
    if (!webglAvailable() || !canvas) {
      status = 'nogl';
      return;
    }
    let ro: ResizeObserver | null = null;
    let disposed = false;
    void (async () => {
      try {
        await Promise.race([Promise.all([document.fonts.load(`600 40px ${DISPLAY_FONT}`), document.fonts.load(`700 40px ${DISPLAY_FONT}`)]), new Promise((r) => setTimeout(r, 1500))]);
      } catch {
        /* fall back to system rounded font */
      }
      if (disposed || !canvas) return;
      try {
        scene = new RideScene(canvas, readPalette());
      } catch {
        status = 'nogl';
        return;
      }
      const fit = () => host && scene?.resize(host.clientWidth, host.clientHeight);
      fit();
      ro = new ResizeObserver(fit);
      if (host) ro.observe(host);
      raf = requestAnimationFrame((t) => frame(t, t));
      await startRide();
    })();

    if (e2e) {
      (window as unknown as { __gatecrash: unknown }).__gatecrash = {
        state: () => (game ? { ...game.snapshot(), paused, status } : { status }),
        advance: (ms: number) => {
          if (paused || confirming) return;
          for (let left = ms; left > 0; left -= STEP) stepAll(Math.min(STEP, left));
          scene?.render();
        },
      };
    }
    return () => {
      disposed = true;
      cancelAnimationFrame(raf);
      ro?.disconnect();
      scene?.dispose();
      scene = null;
      if (e2e) delete (window as unknown as { __gatecrash?: unknown }).__gatecrash;
    };
  });

  function pause() {
    if (!game || game.phase === 'over' || game.phase === 'ending') return;
    paused = true;
  }
  function resume() {
    paused = false;
    confirming = false;
  }
  $effect(() => {
    if (paused && !confirming) void tick().then(() => setTimeout(() => resumeBtn?.focus(), 20));
  });
  $effect(() => {
    if (over) void tick().then(() => resultsBtn?.focus());
  });

  async function endRide() {
    if (!game) return;
    ending = true;
    await game.quit();
    ending = false;
    confirming = false;
    paused = false;
  }
  function results() {
    if (game) router.go(`/rides/${game.ride.id}`);
  }
  function again() {
    void startRide();
  }

  function onkeydown(e: KeyboardEvent) {
    if (status !== 'ready' || !game || e.metaKey || e.ctrlKey || e.altKey) return;
    if (paused || confirming) return; // the dialogs handle their own keys
    if (game.phase === 'over') {
      if (e.key === 'r' || e.key === 'R') {
        e.preventDefault();
        again();
      }
      return;
    }
    const k = e.key;
    let handled = true;
    if (k === 'ArrowLeft' || k === 'a' || k === 'A') game.steer(-1);
    else if (k === 'ArrowRight' || k === 'd' || k === 'D') game.steer(1);
    else if (k >= '1' && k <= '4') game.setLane(Number(k) - 1);
    else if (k === 'ArrowUp' || k === 'w' || k === 'W' || k === ' ') game.commit();
    else if (k === 'Escape' || k === 'p' || k === 'P') pause();
    else handled = false;
    if (handled) {
      e.preventDefault();
      e.stopPropagation();
    }
  }
  function onblur() {
    if (!e2e && status === 'ready') pause();
  }
</script>

<svelte:window {onkeydown} {onblur} />

<div class="ride fixed inset-0 overflow-hidden" bind:this={host}>
  <h1 class="sr-only">Ride{game ? `: ${game.ride.bank_name}` : ''}</h1>
  <canvas bind:this={canvas} class="absolute inset-0 block h-full w-full" class:desat={over} aria-hidden="true"></canvas>

  <div class="sr-only" aria-live="polite" aria-atomic="true" data-testid="live-polite">{polite}</div>
  <div class="sr-only" aria-live="assertive" aria-atomic="true" data-testid="live-assertive">{assertive}</div>

  {#if status === 'loading'}
    <div class="absolute inset-0 grid place-items-center" aria-busy="true">
      <p class="hud flex items-center gap-2 px-4 py-3 font-medium"><Spinner /> Warming up the engine...</p>
    </div>
  {:else if status !== 'ready'}
    <div class="absolute inset-0 grid place-items-center bg-[color-mix(in_srgb,var(--scene-sky-bottom)_70%,transparent)] p-6">
      <div class="hud-strong hud flex max-w-md flex-col gap-3 p-5">
        {#if status === 'nogl'}
          <h2 class="font-display text-xl font-semibold">3D isn't available on this device</h2>
          <ErrorState message="Gatecrash needs WebGL to draw the road. Enable hardware acceleration or try another browser." />
        {:else if status === 'small'}
          <h2 class="font-display text-xl font-semibold">This bank is too small to ride</h2>
          <ErrorState message="Banks need at least 4 questions." />
          <a href="/banks/{bankId}" onclick={link} class="text-sm font-medium text-accent-ink underline">Open bank</a>
        {:else if status === 'missing'}
          <h2 class="font-display text-xl font-semibold">No bank picked</h2>
          <ErrorState message="Pick a bank in the Garage to start a ride." />
        {:else}
          <h2 class="font-display text-xl font-semibold">Couldn't start the ride</h2>
          <ErrorState message="The server didn't return a question. {errorMsg}" onretry={again} />
        {/if}
        <a href="/" onclick={link} class="u-btn u-btn-secondary h-8 self-start px-3">Back to Garage</a>
      </div>
    </div>
  {/if}

  {#if game && status === 'ready'}
    {@const g = game}
    {#if g.boosting && !reduced}<div class="speedlines pointer-events-none absolute inset-0" aria-hidden="true"></div>{/if}

    <div class="pointer-events-none absolute inset-x-0 top-0 flex items-start justify-between gap-4 p-5">
      <div class="pointer-events-auto flex flex-col items-start gap-2">
        <HealthHud health={g.ride.health} pips={g.ride.pips} {reduced} />
        <button type="button" class="hud px-2.5 py-1 text-xs font-semibold text-hud-ink" onclick={pause}><Kbd>Esc</Kbd> Pause</button>
      </div>
      <div class="qwrap flex flex-col items-stretch gap-2">
        {#if g.pres}
          <QuestionCard pres={g.pres} visible={g.cardVisible} remaining={g.remaining} distance={g.distance} {reduced} />
        {/if}
        {#if g.toast}
          {#key g.toast.id}
            <div class="toast hud-strong hud self-center px-4 py-2 text-[15px] font-medium {g.toast.kind}" role="presentation">{g.toast.text}</div>
          {/key}
        {/if}
      </div>
      <div class="pointer-events-auto"><ScoreHud score={g.ride.score} streak={g.ride.streak} pop={g.pop} {reduced} /></div>
    </div>

    <div class="pointer-events-none absolute inset-x-0 bottom-0 flex items-end justify-between gap-4 p-5">
      <Speedometer kmh={g.speedKmh} limit={g.pres?.speed_limit_kmh ?? 0} {reduced} />
      {#if showHints && !coarse}<div class="hints"><KeyHints /></div>{/if}
    </div>

    {#if coarse}
      <p class="hud absolute bottom-28 left-1/2 -translate-x-1/2 px-3 py-1.5 text-sm">Gatecrash plays best on a keyboard.</p>
    {/if}

    {#if g.countdown}
      {#key g.countdown}
        <div class="countdown pointer-events-none absolute inset-0 grid place-items-center" class:still={reduced} aria-hidden="true">
          <span class="hud-num text-[120px] leading-none text-white">{g.countdown}</span>
        </div>
      {/key}
    {/if}

    {#if g.pres}
      <ol aria-label="Gates" class="sr-only">
        {#each g.pres.options as opt, i (i)}
          <li aria-current={i === g.lane ? 'true' : undefined}>Lane {LETTERS[i]}: {opt}{i === g.lane ? ' (your lane)' : ''}</li>
        {/each}
      </ol>
    {/if}

    {#if g.netError}
      <div class="absolute inset-x-0 top-1/2 flex justify-center">
        <div class="hud-strong hud flex max-w-md flex-col gap-3 p-4" role="alert">
          <p class="font-medium">Lost touch with the server. {g.netError.message}</p>
          <div class="flex gap-2">
            {#if !g.netError.fatal}<Button variant="primary" onclick={() => g.retry()}>Retry</Button>{/if}
            <Button onclick={results}>See results</Button>
          </div>
        </div>
      </div>
    {/if}

    {#if over}
      <div class="absolute inset-0 grid place-items-center bg-[rgb(var(--u-shadow-rgb)/0.25)] p-6">
        <div class="hud-strong hud flex w-[480px] max-w-full flex-col gap-4 p-6" role="dialog" aria-modal="true" aria-labelledby="over-h">
          <h2 id="over-h" class="font-display text-3xl font-semibold">{g.overTitle ?? 'Ride over'}</h2>
          <dl class="grid grid-cols-3 gap-3 text-center">
            <div><dt class="hud-label">Score</dt><dd class="hud-num text-2xl">{int(g.ride.score)}</dd></div>
            <div><dt class="hud-label">Gates</dt><dd class="hud-num text-2xl">{g.ride.gates}</dd></div>
            <div><dt class="hud-label">Best streak</dt><dd class="hud-num text-2xl">{g.ride.best_streak}</dd></div>
          </dl>
          <p class="text-center text-base">Rating <span class="hud-num">{g.ride.rating}</span> (± {g.ride.rating_pm})</p>
          <div class="flex justify-center gap-2">
            <Button variant="primary" bind:el={resultsBtn} onclick={results}>See results <Kbd>Enter</Kbd></Button>
            <Button onclick={again}>Ride again <Kbd>R</Kbd></Button>
          </div>
        </div>
      </div>
    {/if}

    <Modal open={paused && !confirming} title="Paused" onclose={resume} width={460}>
      <div class="flex flex-col gap-4">
        <Button variant="primary" bind:el={resumeBtn} onclick={resume}>Resume <Kbd>Esc</Kbd></Button>
        <div class="flex items-center justify-between gap-3">
          <span class="text-sm font-medium" id="rm-label">Reduced motion</span>
          <Segmented label="Reduced motion" size="sm" value={motion.mode} onchange={(v: MotionMode) => motion.set(v)} options={[{ value: 'auto', label: 'Auto' }, { value: 'on', label: 'On' }, { value: 'off', label: 'Off' }]} />
        </div>
        {#if g.pres}
          <details class="rounded-md border border-line px-3 py-2 text-sm">
            <summary class="cursor-pointer font-medium">Current question</summary>
            <p class="mt-2">{g.pres.stem}</p>
            <ol class="mt-1 flex flex-col gap-0.5">
              {#each g.pres.options as o, i (i)}<li><strong>{LETTERS[i]}:</strong> {o}</li>{/each}
            </ol>
          </details>
        {/if}
        <div class="text-xs text-ink-2"><KeyHints /></div>
      </div>
      {#snippet footer()}
        <Button variant="danger" onclick={() => (confirming = true)}>End ride</Button>
      {/snippet}
    </Modal>
    <ConfirmDialog
      open={confirming}
      title="End this ride?"
      message="You keep your results so far."
      confirmLabel="End ride"
      cancelLabel="Keep riding"
      danger
      busy={ending}
      onconfirm={endRide}
      oncancel={() => (confirming = false)}
    />
  {/if}
</div>

<svelte:document
  onkeydown={(e) => {
    if (over && e.key === 'Enter' && document.activeElement === document.body) {
      e.preventDefault();
      results();
    }
  }}
/>

<style>
  .ride { background: linear-gradient(var(--scene-sky-top), var(--scene-sky-bottom)); }
  canvas { transition: filter 600ms; }
  .desat { filter: saturate(0.7); }
  .qwrap { width: min(820px, calc(100vw - 520px)); min-width: 360px; }
  @media (max-width: 900px) { .qwrap { width: auto; flex: 1; min-width: 0; } .hints { display: none; } }
  .toast { max-width: 100%; animation: toast-in 200ms var(--ease-out-quick); }
  .toast.ok { box-shadow: inset 4px 0 0 var(--success), var(--shadow-hud); }
  .toast.bad { box-shadow: inset 4px 0 0 var(--fail), var(--shadow-hud); }
  @keyframes toast-in { from { opacity: 0; transform: translateY(-4px); } }
  .countdown span { text-shadow: 0 4px 0 rgb(var(--u-shadow-rgb) / 0.35), 0 0 30px rgb(var(--u-shadow-rgb) / 0.25); animation: count 700ms var(--ease-pop); }
  .countdown.still span { animation: fade 300ms linear; }
  @keyframes count { from { transform: scale(0.8); opacity: 0.4; } }
  @keyframes fade { from { opacity: 0; } }
  .speedlines {
    background:
      repeating-linear-gradient(90deg, transparent 0 46px, color-mix(in srgb, var(--boost) 55%, transparent) 46px 48px, transparent 48px 90px);
    mask-image: radial-gradient(ellipse at center, transparent 45%, black 85%);
    opacity: 0.55;
    animation: lines 240ms linear infinite;
  }
  @keyframes lines { to { background-position: 0 60px; } }
</style>
