<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, unwrap, ApiError, reason } from '../../lib/api/client';
  import type { RideStarted, RideSummary } from '../../lib/api/types';
  import { router, link } from '../../lib/router.svelte';
  import { routeParam } from '..';
  import { motion, type MotionMode } from '../../lib/stores/motion.svelte';
  import { toasts } from '../../lib/stores/toast.svelte';
  import { RideScene, readPalette, webglAvailable } from '../../lib/ride/scene';
  import { Wildlife } from '../../lib/ride/wildlife';
  import { DISPLAY_FONT } from '../../lib/ride/textures';
  import { RideGame } from '../../lib/ride/game.svelte';
  import { sound } from '../../lib/ride/sound.svelte';
  import { saveRunImage } from '../../lib/ride/runImage';
  import { load, save, savedPips } from '../../lib/game/lanes';
  import { spokenTime, medalName, tz } from '../../lib/game/speedrun';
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
  import LaneStrip from '../../lib/ride/hud/LaneStrip.svelte';
  import SpeedLines from '../../lib/ride/hud/SpeedLines.svelte';
  import RunTimer from '../../lib/ride/hud/RunTimer.svelte';
  import RunCard from '../../lib/ride/hud/RunCard.svelte';

  type Status = 'loading' | 'ready' | 'error' | 'small' | 'nogl' | 'missing';

  const bankId = routeParam(router.path, 'bank');
  const q = router.query;
  const mode: 'classic' | 'speedrun' = q.get('mode') === 'speedrun' ? 'speedrun' : 'classic';
  const pips = (() => {
    const n = Number(q.get('pips'));
    return Number.isInteger(n) && n >= 1 && n <= 10 ? n : savedPips();
  })();
  let seed = (() => {
    const n = Number(q.get('seed'));
    return Number.isInteger(n) && n >= 1 && n <= 999999 ? n : 1;
  })();
  let newCourse = q.get('new') === '1';
  const e2e = q.get('e2e') === '1';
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
  let restarting = $state(false);
  let polite = $state('');
  let assertive = $state('');
  let hintsSeen = $state(Number(load(HINT_KEY)) || 0);
  let resumeBtn: HTMLButtonElement | null = $state(null);
  let resultsBtn: HTMLButtonElement | null = $state(null);
  let againBtn: HTMLButtonElement | null = $state(null);
  let keepBtn: HTMLButtonElement | null = $state(null);
  let summary = $state<RideSummary | null>(null);
  let summaryError = $state<string | null>(null);
  let ghostPos = $state<{ x: number; y: number } | null>(null);
  const coarse = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches;

  let scene: RideScene | null = null;
  let raf = 0;
  let flip = false;

  const reduced = $derived(motion.reduced);
  const over = $derived(game?.phase === 'over');
  const isRun = $derived(game?.ride.mode === 'speedrun');
  const runCard = $derived(over && isRun && game?.ride.end_reason === 'finished');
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
    restarting = status === 'ready' && (game?.ride.gates ?? 0) > 0;
    status = 'loading';
    game = null;
    paused = false;
    summary = null;
    summaryError = null;
    try {
      const body =
        mode === 'speedrun'
          ? { bank_id: bankId, pips, mode, ...(newCourse ? {} : { seed }), new_course: newCourse, tz: tz() }
          : { bank_id: bankId, pips, mode, new_course: false, tz: tz() };
      const r: RideStarted = await unwrap(api.POST('/api/rides', { body }));
      if (r.ride.course) seed = r.ride.course.seed;
      newCourse = false;
      const g = new RideGame(r.ride, r.presentation, {
        answer: (rideId, b) => unwrap(api.POST('/api/rides/{ride_id}/answers', { params: { path: { ride_id: rideId } }, body: b })),
        quit: (rideId) => unwrap(api.POST('/api/rides/{ride_id}/quit', { params: { path: { ride_id: rideId } } })),
        announce,
        reduced: () => motion.reduced,
        cue: (c) => sound.play(c),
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
      if (r.ride.mode === 'speedrun') void loadGhost(g, r.ride.bank_id, r.ride.course?.seed ?? seed);
    } catch (e) {
      if (e instanceof ApiError && e.status === 409 && (e.problem?.type ?? '').endsWith('bank-too-small')) status = 'small';
      else {
        errorMsg = e instanceof ApiError && e.status === 404 ? 'That bank no longer exists.' : reason(e);
        status = 'error';
      }
    } finally {
      restarting = false;
    }
  }

  async function loadGhost(g: RideGame, bank: number, s: number) {
    try {
      const gh = await unwrap(api.GET('/api/banks/{bank_id}/courses/{seed}/ghost', { params: { path: { bank_id: bank, seed: s } } }));
      g.setGhost(gh.pb?.gates ?? null);
    } catch {
      g.setGhost(null); // the ghost is optional scenery
    }
  }

  async function loadSummary() {
    if (!game) return;
    summaryError = null;
    try {
      summary = await unwrap(api.GET('/api/rides/{ride_id}', { params: { path: { ride_id: game.ride.id } } }));
      const r = summary.run;
      announce(`Finished in ${spokenTime(summary.ride.official_ms)}. ${r.medal ? `${medalName(r.medal)} medal.` : 'No medal yet.'}`);
    } catch (e) {
      summaryError = reason(e);
    }
  }
  $effect(() => {
    if (runCard && !summary && !summaryError) void loadSummary();
  });

  function stepAll(dt: number) {
    if (!game || !scene) return;
    game.step(dt);
    if (scene.wild) scene.wild.frequency = game.pres?.difficulty_label === 'hard' ? 0.4 : game.pres?.difficulty_label === 'medium' ? 0.7 : 1;
    scene.update(dt / 1000, {
      bikeZ: game.bikeZ,
      gateZ: game.gateZ,
      lane: game.lane,
      speed: game.speedKmh,
      boosting: game.boosting,
      reduced: motion.reduced,
      over: game.phase === 'over',
      ghostZ: game.ghostZ,
      ghostLane: game.ghostLane,
    });
    if (host) ghostPos = scene.ghostLabel(host.clientWidth, host.clientHeight, game.bikeZ);
  }

  function frame(now: number, last: number) {
    const dt = Math.min(50, now - last);
    const running = !!game && !paused && !confirming && status === 'ready';
    if (!running && game && status === 'ready' && (paused || confirming)) game.addPaused(now - last);
    if (!e2e && running) stepAll(dt);
    else if (scene) scene.update(0, { bikeZ: game?.bikeZ ?? 0, lane: game?.lane ?? 1, speed: 0, boosting: false, reduced: motion.reduced, over: false, ghostZ: game?.ghostZ ?? null, ghostLane: game?.ghostLane ?? 0 });
    // No continuous engine: the bike only makes noise when an answer is locked in (see game.commit).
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
        scene.addWildlife((s, p, b) => new Wildlife(s, p, b));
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
        state: () =>
          game
            ? { ...game.snapshot(), paused, status, muted: sound.muted, strip: !!document.querySelector('[data-testid="lane-strip"]'), wildlife: scene?.wild?.alive ?? 0 }
            : { status, muted: sound.muted },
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
      sound.stopEngine();
      if (e2e) delete (window as unknown as { __gatecrash?: unknown }).__gatecrash;
    };
  });

  function pause() {
    if (!game || game.phase === 'over' || game.phase === 'ending' || game.phase === 'cleared') return;
    paused = true;
    if (game.ride.mode === 'speedrun') announce(`Paused. ${spokenTime(game.runMs)}.`);
  }
  function resume() {
    paused = false;
    confirming = false;
  }
  $effect(() => {
    if (paused && !confirming) void tick().then(() => setTimeout(() => resumeBtn?.focus(), 20));
  });
  $effect(() => {
    if (over) void tick().then(() => (runCard ? againBtn : resultsBtn)?.focus());
  });
  $effect(() => {
    if (runCard && (summary || summaryError)) void tick().then(() => againBtn?.focus());
  });
  $effect(() => {
    if (game?.phase === 'cleared') void tick().then(() => keepBtn?.focus());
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
  async function saveImage() {
    if (!summary) return;
    try {
      await saveRunImage(summary);
    } catch {
      toasts.push('error', "Couldn't save the image. Try again.");
    }
  }

  function onkeydown(e: KeyboardEvent) {
    sound.unlock();
    if (status !== 'ready' || !game || e.metaKey || e.ctrlKey || e.altKey) return;
    if (paused || confirming) return; // the dialogs handle their own keys
    const k = e.key;
    if (k === 'm' || k === 'M') {
      e.preventDefault();
      sound.toggle();
      return;
    }
    if (game.phase === 'over') {
      if (k === 'r' || k === 'R') {
        e.preventDefault();
        again();
      }
      return;
    }
    if (game.phase === 'cleared') {
      if (k === 'f' || k === 'F') {
        e.preventDefault();
        void game.quit();
      }
      return;
    }
    let handled = true;
    if (k === 'ArrowLeft' || k === 'a' || k === 'A') game.steer(-1);
    else if (k === 'ArrowRight' || k === 'd' || k === 'D') game.steer(1);
    else if (k >= '1' && k <= '4') game.setLane(Number(k) - 1);
    else if (k === 'ArrowUp' || k === 'w' || k === 'W' || k === ' ') game.commit();
    else if (k === 'Escape' || k === 'p' || k === 'P') pause();
    else if ((k === 'r' || k === 'R') && game.ride.mode === 'speedrun') again();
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

<svelte:window {onkeydown} {onblur} onpointerdown={() => sound.unlock()} />

<div class="ride fixed inset-0 overflow-hidden" bind:this={host}>
  <h1 class="sr-only">{mode === 'speedrun' ? 'Speedrun' : 'Ride'}{game ? `: ${game.ride.bank_name}` : ''}</h1>
  <canvas bind:this={canvas} class="absolute inset-0 block h-full w-full" class:desat={over && !runCard} aria-hidden="true"></canvas>

  <div class="sr-only" aria-live="polite" aria-atomic="true" data-testid="live-polite">{polite}</div>
  <div class="sr-only" aria-live="assertive" aria-atomic="true" data-testid="live-assertive">{assertive}</div>

  {#if status === 'loading'}
    <div class="absolute inset-0 grid place-items-center" aria-busy="true">
      <p class="hud flex items-center gap-2 px-4 py-3 font-medium"><Spinner /> {restarting ? 'Restarting' : 'Warming up the engine...'}</p>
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
    {@const hidden = paused && isRun}
    {#if g.boosting && !reduced}<SpeedLines />{/if}

    <div class="pointer-events-none absolute inset-x-0 top-0 flex items-start justify-between gap-4 p-5">
      <div class="side pointer-events-auto flex flex-col items-start gap-2">
        {#if g.ride.mode === 'speedrun'}
          <RunTimer ms={g.runMs} cleared={g.ride.cleared_count} target={g.ride.target_count} penalty={g.penaltyFlash} chip={g.splitChip} last={g.lastSplit} {reduced} />
        {:else if g.ride.health != null && g.ride.pips != null}
          <HealthHud health={g.ride.health} pips={g.ride.pips} streak={g.ride.streak} heal={g.heal} {reduced} />
        {/if}
        <div class="flex gap-1.5">
          <button type="button" class="hud px-2.5 py-1 text-xs font-semibold text-hud-ink" onclick={pause}><Kbd>Esc</Kbd> Pause</button>
          <button type="button" class="hud px-2.5 py-1 text-xs font-semibold text-hud-ink" aria-pressed={sound.muted} onclick={() => sound.toggle()} data-testid="mute">
            <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true" class="mr-0.5 inline align-[-2px]"><path d="M2 6h3l4-3v10L5 10H2z" fill="currentColor" />{#if sound.muted}<path d="m11 6 4 4m0-4-4 4" stroke="currentColor" stroke-width="1.6" />{:else}<path d="M11.5 5.5a3.5 3.5 0 0 1 0 5" fill="none" stroke="currentColor" stroke-width="1.6" />{/if}</svg>
            <Kbd>M</Kbd> {sound.muted ? 'Sound off' : 'Sound on'}
          </button>
        </div>
      </div>
      <div class="qwrap flex flex-col items-stretch gap-2">
        {#if hidden}
          <p class="hud px-5 py-4 text-center font-display text-xl font-semibold">Paused: timer stopped</p>
        {:else}
          {#if g.why}
            {#key g.why.id}
              <div class="why hud-strong hud px-4 py-2.5" class:long={g.why.text.length > 110} data-testid="why-banner">
                <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true" class="mt-0.5 shrink-0"><circle cx="9" cy="9" r="8" fill="var(--fail)" /><path d="M9 4.5v5.5M9 12.6v.4" stroke="#fff" stroke-width="2" stroke-linecap="round" /></svg>
                <span>{g.why.text}</span>
              </div>
            {/key}
          {/if}
          {#if g.pres}
            <QuestionCard pres={g.pres} visible={g.cardVisible} remaining={g.remaining} distance={g.distance} {reduced} />
          {/if}
        {/if}
      </div>
      <div class="side pointer-events-auto flex justify-end">
        {#if g.ride.mode !== 'speedrun'}<ScoreHud score={g.ride.score} streak={g.ride.streak} pop={g.pop} {reduced} />{/if}
      </div>
    </div>

    {#if ghostPos && !hidden}
      <span class="ghostchip pointer-events-none absolute" style="left:{ghostPos.x}px;top:{ghostPos.y}px" aria-hidden="true" data-testid="ghost-label">Best</span>
    {/if}

    <div class="speedo pointer-events-none absolute left-6 flex items-end gap-4">
      <Speedometer kmh={g.speedKmh} limit={g.pres?.speed_limit_kmh ?? 0} {reduced} />
    </div>
    {#if showHints && !coarse}<div class="hints pointer-events-none absolute right-6"><KeyHints /></div>{/if}

    {#if g.pres && g.cardVisible && !hidden && !over && g.phase !== 'cleared'}
      <LaneStrip options={g.pres.options} lane={g.lane} onpick={(i) => g.setLane(i)} />
    {/if}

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
          <li aria-current={i === g.lane ? 'true' : undefined}>Lane {i + 1}: {opt}{i === g.lane ? ' (your lane)' : ''}</li>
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

    {#if g.phase === 'cleared'}
      <div class="absolute inset-0 grid place-items-center p-6">
        {#if !reduced}<div class="confetti pointer-events-none absolute inset-0" aria-hidden="true"></div>{/if}
        <div class="hud-strong hud flex w-[520px] max-w-full flex-col items-center gap-3 p-6 text-center" role="dialog" aria-modal="true" aria-labelledby="clr-h">
          <h2 id="clr-h" class="font-display text-[56px] leading-[60px] font-semibold">Bank cleared!</h2>
          <p class="text-base">Every question answered right at least once.</p>
          <div class="flex gap-2">
            <Button variant="primary" bind:el={keepBtn} onclick={() => g.keepRiding()}>Keep riding (review) <Kbd>Enter</Kbd></Button>
            <Button onclick={() => void g.quit()}>Finish <Kbd>F</Kbd></Button>
          </div>
        </div>
      </div>
    {/if}

    {#if over}
      <div class="absolute inset-0 grid place-items-center bg-[rgb(var(--u-shadow-rgb)/0.2)] p-6">
        {#if runCard}
          <RunCard sum={summary} error={summaryError} {reduced} onagain={again} onretry={() => void loadSummary()} onsave={() => void saveImage()} bind:againEl={againBtn} />
        {:else}
          {@const title = g.ride.end_reason === 'finished' ? 'Bank cleared' : g.ride.end_reason === 'health' ? 'Nice ride.' : isRun ? 'Run ended.' : 'Ride ended.'}
          <div class="hud-strong hud flex w-[480px] max-w-full flex-col gap-4 p-6" role="dialog" aria-modal="true" aria-labelledby="over-h">
            <h2 id="over-h" class="font-display text-3xl font-semibold">{title}</h2>
            {#if isRun}
              <p class="text-base">Runs only count when you clear the course. Ready for another go?</p>
            {:else}
              <p class="text-base">{g.ride.gates} {g.ride.gates === 1 ? 'gate' : 'gates'}, {g.ride.correct_count} right.{g.ride.gates - g.ride.correct_count > 0 ? ` ${g.ride.gates - g.ride.correct_count} questions to rematch next time.` : ''}</p>
              <dl class="grid grid-cols-2 gap-3 text-center">
                <div><dt class="hud-label">Score</dt><dd class="hud-num text-2xl">{g.ride.score}</dd></div>
                <div><dt class="hud-label">Best streak</dt><dd class="hud-num text-2xl">{g.ride.best_streak}</dd></div>
              </dl>
              <p class="text-center text-base">Rating <span class="hud-num">{g.ride.rating}</span> (± {g.ride.rating_pm})</p>
            {/if}
            <div class="flex justify-center gap-2">
              <Button variant="primary" bind:el={resultsBtn} onclick={results}>See results <Kbd>Enter</Kbd></Button>
              <Button onclick={again}>{isRun ? 'Run again' : 'Ride again'} <Kbd>R</Kbd></Button>
            </div>
          </div>
        {/if}
      </div>
    {/if}

    <Modal open={paused && !confirming} title="Paused" onclose={resume} width={460}>
      <div class="flex flex-col gap-4">
        <Button variant="primary" bind:el={resumeBtn} onclick={resume}>Resume <Kbd>Esc</Kbd></Button>
        <div class="flex items-center justify-between gap-3">
          <span class="text-sm font-medium" id="rm-label">Reduced motion</span>
          <Segmented label="Reduced motion" size="sm" value={motion.mode} onchange={(v: MotionMode) => motion.set(v)} options={[{ value: 'auto', label: 'Auto' }, { value: 'on', label: 'On' }, { value: 'off', label: 'Off' }]} />
        </div>
        {#if g.pres && !isRun}
          <details class="rounded-md border border-line px-3 py-2 text-sm">
            <summary class="cursor-pointer font-medium">Current question</summary>
            <p class="mt-2">{g.pres.stem}</p>
            <ol class="mt-1 flex flex-col gap-0.5">
              {#each g.pres.options as o, i (i)}<li><strong>{i + 1}:</strong> {o}</li>{/each}
            </ol>
          </details>
        {/if}
        <div class="text-xs text-ink-2"><KeyHints /></div>
      </div>
      {#snippet footer()}
        <Button variant="danger" onclick={() => (confirming = true)}>{isRun ? 'End run' : 'End ride'}</Button>
      {/snippet}
    </Modal>
    <ConfirmDialog
      open={confirming}
      title={isRun ? 'End this run?' : 'End this ride?'}
      message={isRun ? "Unfinished runs don't count toward records." : 'You keep your results so far.'}
      confirmLabel={isRun ? 'End run' : 'End ride'}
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
    if (e.key !== 'Enter' || document.activeElement !== document.body) return;
    if (game?.phase === 'cleared') {
      e.preventDefault();
      game.keepRiding();
    } else if (over && !runCard) {
      e.preventDefault();
      results();
    }
  }}
/>

<style>
  .ride { background: linear-gradient(var(--scene-sky-top), var(--scene-sky-bottom)); }
  canvas { transition: filter 600ms; }
  .desat { filter: saturate(0.7); }
  .side { flex: 0 0 236px; }
  .qwrap { width: min(820px, calc(100vw - 560px)); min-width: 360px; }
  @media (max-width: 900px) { .qwrap { width: auto; flex: 1; min-width: 0; } .hints { display: none; } .side { flex-basis: auto; } }
  .speedo, .hints { bottom: calc(var(--strip-h) + 32px); }
  .why {
    display: flex; gap: 10px; align-items: flex-start;
    background: var(--u-danger-soft); color: var(--u-ink); box-shadow: inset 4px 0 0 var(--fail), var(--shadow-hud);
    font-weight: 600; font-size: 18px; line-height: 24px;
  }
  .why.long { font-size: 15px; line-height: 20px; }
  .ghostchip {
    transform: translate(-50%, -100%); border-radius: 999px; padding: 2px 10px; font-size: 13px; font-weight: 700;
    background: var(--ghost-rider); color: #06243a; box-shadow: var(--shadow-hud);
  }
  .countdown span { text-shadow: 0 4px 0 rgb(var(--u-shadow-rgb) / 0.35), 0 0 30px rgb(var(--u-shadow-rgb) / 0.25); animation: count 700ms var(--ease-pop); }
  .countdown.still span { animation: fade 300ms linear; }
  @keyframes count { from { transform: scale(0.8); opacity: 0.4; } }
  @keyframes fade { from { opacity: 0; } }
  .confetti {
    background:
      radial-gradient(circle, var(--lane-a) 3px, transparent 4px) 0 0 / 90px 80px,
      radial-gradient(circle, var(--lane-b) 3px, transparent 4px) 30px 20px / 110px 90px,
      radial-gradient(circle, var(--lane-c) 3px, transparent 4px) 60px 40px / 70px 100px,
      radial-gradient(circle, var(--lane-d) 3px, transparent 4px) 10px 60px / 120px 70px;
    animation: fall 1800ms linear 1 forwards;
  }
  @keyframes fall { from { transform: translateY(-40%); opacity: 1; } to { transform: translateY(30%); opacity: 0; } }
</style>
