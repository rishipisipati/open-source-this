<script lang="ts">
  // VR ride (WebXR, e.g. Meta Quest Browser). Same RideGame controller and server rules as the desktop Ride;
  // only presentation and input differ: first person on the bike, an in-world HUD, Touch controllers.
  // Outside a headset the same view runs as a first-person preview with the keyboard.
  import { onMount } from 'svelte';
  import { api, unwrap, ApiError, reason } from '../../lib/api/client';
  import type { RideStarted } from '../../lib/api/types';
  import { router, link } from '../../lib/router.svelte';
  import { routeParam } from '..';
  import { motion } from '../../lib/stores/motion.svelte';
  import { RideScene, readPalette, webglAvailable } from '../../lib/ride/scene';
  import { Wildlife } from '../../lib/ride/wildlife';
  import { DISPLAY_FONT } from '../../lib/ride/textures';
  import { RideGame } from '../../lib/ride/game.svelte';
  import { sound, type Cue } from '../../lib/ride/sound.svelte';
  import { VrHud, type BoardState, type DashState } from '../../lib/ride/vrHud';
  import { XrInput, type XrAction } from '../../lib/ride/xrInput';
  import { savedPips } from '../../lib/game/lanes';
  import { runTime, deltaText, tz } from '../../lib/game/speedrun';
  import Spinner from '../../lib/components/Spinner.svelte';

  type Status = 'idle' | 'loading' | 'ready' | 'error' | 'small' | 'nogl' | 'missing';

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

  let canvas: HTMLCanvasElement | null = $state(null);
  let host: HTMLDivElement | null = $state(null);
  let status = $state<Status>('idle');
  let errorMsg = $state('');
  let game = $state<RideGame | null>(null);
  let paused = $state(false);
  let xrSupported = $state<boolean | null>(null);
  let xrReason = $state('');
  let inXR = $state(false);
  let gates = $state(0);

  let scene: RideScene | null = null;
  let hud: VrHud | null = null;
  let session: XRSession | null = null;
  const input = new XrInput();
  let lastWall = 0;
  let ending = false;

  const HAPTIC: Partial<Record<Cue, [number, number]>> = {
    correct: [0.35, 60],
    wrong: [1, 220],
    penalty: [0.8, 160],
    rev: [0.3, 90],
    count: [0.12, 30],
    go: [0.4, 80],
    heal: [0.3, 60],
    fanfare: [0.5, 200],
  };

  function cue(c: Cue) {
    sound.play(c);
    const h = HAPTIC[c];
    if (h) input.pulse(session, h[0], h[1]);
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
        announce: () => {},
        reduced: () => motion.reduced,
        cue,
        onQuestionShown: () => {},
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
    }
  }

  async function loadGhost(g: RideGame, bank: number, s: number) {
    try {
      const gh = await unwrap(api.GET('/api/banks/{bank_id}/courses/{seed}/ghost', { params: { path: { bank_id: bank, seed: s } } }));
      g.setGhost(gh.pb?.gates ?? null);
    } catch {
      g.setGhost(null);
    }
  }

  // ------------------------------------------------------------------ XR session
  async function enterVR() {
    sound.unlock();
    if (!navigator.xr || !scene) return;
    try {
      const s = await navigator.xr.requestSession('immersive-vr', { optionalFeatures: ['local-floor'] });
      session = s;
      s.addEventListener('end', onSessionEnd);
      s.addEventListener('visibilitychange', () => {
        if (s.visibilityState !== 'visible') pause();
      });
      await scene.renderer.xr.setSession(s);
      inXR = true;
      if (!game || status !== 'ready') await startRide();
    } catch (e) {
      xrReason = `Couldn't enter VR: ${e instanceof Error ? e.message : String(e)}`;
    }
  }

  function onSessionEnd() {
    session = null;
    inXR = false;
    pause();
    if (host && scene) scene.resize(host.clientWidth, host.clientHeight);
  }

  function exitVR() {
    void session?.end().catch(() => {});
  }

  async function preview() {
    sound.unlock();
    if (!game || status !== 'ready') await startRide();
  }

  // ------------------------------------------------------------------ actions
  const running = () => !!game && status === 'ready' && !paused;

  function pause() {
    if (!game || game.phase === 'over' || game.phase === 'ending' || game.phase === 'cleared') return;
    paused = true;
  }
  function resume() {
    paused = false;
  }
  async function endRide() {
    if (!game || ending) return;
    ending = true;
    await game.quit();
    ending = false;
    paused = false;
  }
  function results() {
    if (!game) return;
    const id = game.ride.id;
    exitVR();
    router.go(`/rides/${id}`);
  }

  function act(a: XrAction) {
    sound.unlock();
    const g = game;
    if (!g || status !== 'ready') {
      if (a === 'commit' && (status === 'error' || status === 'small' || status === 'missing')) void startRide();
      if (a === 'menu') exitVR();
      return;
    }
    if (g.netError) {
      if (a === 'commit' && !g.netError.fatal) g.retry();
      else if (a === 'menu') results();
      return;
    }
    if (paused) {
      if (a === 'commit' || a === 'menu') resume();
      else if (a === 'alt') void endRide();
      return;
    }
    if (g.phase === 'over') {
      if (a === 'commit') void startRide();
      else if (a === 'menu') results();
      return;
    }
    if (g.phase === 'cleared') {
      if (a === 'commit') g.keepRiding();
      else if (a === 'menu' || a === 'alt') void g.quit();
      return;
    }
    if (a === 'left' || a === 'right') {
      const before = g.lane;
      g.steer(a === 'left' ? -1 : 1);
      if (g.lane !== before) input.pulse(session, 0.15, 20);
    } else if (a === 'commit') g.commit();
    else if (a === 'menu') pause();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    const k = e.key;
    let a: XrAction | null = null;
    if (k === 'ArrowLeft' || k === 'a' || k === 'A') a = 'left';
    else if (k === 'ArrowRight' || k === 'd' || k === 'D') a = 'right';
    else if (k === 'ArrowUp' || k === 'w' || k === 'W' || k === ' ' || k === 'Enter') a = 'commit';
    else if (k === 'Escape' || k === 'p' || k === 'P') a = 'menu';
    else if (k === 'e' || k === 'E') a = 'alt';
    else if (k === 'm' || k === 'M') {
      sound.toggle();
      e.preventDefault();
      return;
    } else if (game && k >= '1' && k <= '4') {
      game.setLane(Number(k) - 1);
      e.preventDefault();
      return;
    }
    if (!a || status === 'idle') return;
    e.preventDefault();
    act(a);
  }

  // ------------------------------------------------------------------ HUD
  function dashState(g: RideGame, hints: boolean): DashState | null {
    if (!g.pres || g.phase === 'over' || g.phase === 'ending' || g.phase === 'cleared' || g.phase === 'countdown') return null;
    const split = g.splitChip?.split ?? null;
    return {
      mode: g.ride.mode,
      health: g.ride.health ?? null,
      pips: g.ride.pips ?? null,
      streak: g.ride.streak,
      score: g.ride.score,
      runText: g.speedrun ? runTime(Math.floor(g.runMs / 100) * 100) : null,
      progress: g.speedrun ? `${g.ride.cleared_count ?? 0}/${g.ride.target_count ?? 0}` : null,
      splitText: split && split.pb_delta_ms != null ? deltaText(split.pb_delta_ms) : null,
      splitAhead: !!split && split.pb_delta_ms != null && split.pb_delta_ms < 0,
      kmh: Math.round(g.speedKmh / 5) * 5,
      limit: g.pres.speed_limit_kmh,
      stem: g.cardVisible ? g.pres.stem : null,
      seq: g.pres.seq,
      options: g.cardVisible ? g.pres.options : [],
      lane: g.lane,
      committed: g.committed,
      remaining: Math.round(g.remaining / 5) * 5,
      distance: g.distance,
      why: g.why?.text ?? null,
      hint: hints ? 'Stick: change lane  ·  Trigger: lock in  ·  B/Y: pause' : null,
    };
  }

  function boardState(g: RideGame | null): BoardState | null {
    if (status === 'loading') return { title: 'Warming up…' };
    if (status === 'error') return { title: "Couldn't start", lines: [errorMsg], hint: 'Trigger: try again  ·  B/Y: exit VR', tone: 'bad' };
    if (status === 'small') return { title: 'Bank too small', lines: ['Banks need at least 4 questions.'], hint: 'B/Y: exit VR', tone: 'bad' };
    if (status === 'missing') return { title: 'No bank picked', hint: 'B/Y: exit VR', tone: 'bad' };
    if (!g) return null;
    if (g.netError) return { title: 'Lost the server', lines: [g.netError.message], hint: g.netError.fatal ? 'B/Y: results' : 'Trigger: retry  ·  B/Y: results', tone: 'bad' };
    if (paused) {
      const lines = g.speedrun ? [`Timer stopped at ${runTime(g.runMs)}`] : [`${g.ride.gates} gates · ${g.ride.score} pts`];
      return { title: 'Paused', lines, hint: 'Trigger: resume  ·  A/X: end ride' };
    }
    if (g.phase === 'cleared') return { title: 'Bank cleared!', lines: ['Every question answered right at least once.'], hint: 'Trigger: keep riding  ·  B/Y: finish', tone: 'good' };
    if (g.phase === 'over') {
      const r = g.ride;
      if (g.speedrun) {
        const done = r.end_reason === 'finished';
        return {
          title: done ? 'Course cleared' : 'Run ended',
          lines: done ? [`Official time ${runTime(r.official_ms)}`, `${(r.penalty_ms ?? 0) / 1000}s in penalties`] : ['Runs only count when you clear the course.'],
          hint: 'Trigger: run again  ·  B/Y: results',
          tone: done ? 'good' : 'normal',
        };
      }
      const title = r.end_reason === 'finished' ? 'Bank cleared' : r.end_reason === 'health' ? 'Nice ride.' : 'Ride ended.';
      return {
        title,
        lines: [`${r.gates} ${r.gates === 1 ? 'gate' : 'gates'}, ${r.correct_count} right · ${r.score} pts`, `Rating ${r.rating} (± ${r.rating_pm})`],
        hint: 'Trigger: ride again  ·  B/Y: results',
      };
    }
    if (g.countdown) return { title: g.countdown, big: true };
    return null;
  }

  // ------------------------------------------------------------------ frame loop (XR-aware)
  function frame() {
    const now = performance.now();
    const wall = lastWall ? now - lastWall : 0;
    lastWall = now;
    if (!scene) return;
    if (session) for (const a of input.poll(session)) act(a);
    const g = game;
    if (g && running()) {
      const dt = Math.min(50, wall);
      g.step(dt);
      if (scene.wild) scene.wild.frequency = g.pres?.difficulty_label === 'hard' ? 0.4 : g.pres?.difficulty_label === 'medium' ? 0.7 : 1;
      scene.update(dt / 1000, { bikeZ: g.bikeZ, gateZ: g.gateZ, lane: g.lane, speed: g.speedKmh, boosting: g.boosting, reduced: motion.reduced, over: g.phase === 'over', ghostZ: g.ghostZ, ghostLane: g.ghostLane });
      gates = g.ride.gates;
    } else {
      // paused / overlay: wall time (including frames the headset skipped while its menu was up) counts as paused
      if (g && status === 'ready' && paused) g.addPaused(wall);
      scene.update(0, { bikeZ: g?.bikeZ ?? 0, lane: g?.lane ?? 1, speed: 0, boosting: false, reduced: motion.reduced, over: false, ghostZ: g?.ghostZ ?? null, ghostLane: g?.ghostLane ?? 0 });
    }
    hud?.setDash(g && status === 'ready' && !paused && !g.netError ? dashState(g, g.ride.gates < 3) : null);
    hud?.setBoard(status === 'idle' ? null : boardState(g));
    scene.render();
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
        /* system font fallback */
      }
      if (disposed || !canvas) return;
      try {
        const palette = readPalette();
        scene = new RideScene(canvas, palette);
        scene.addWildlife((s, p, b) => new Wildlife(s, p, b));
        hud = new VrHud(scene.enableXR(), palette);
      } catch {
        status = 'nogl';
        return;
      }
      const fit = () => host && scene?.resize(host.clientWidth, host.clientHeight);
      fit();
      ro = new ResizeObserver(fit);
      if (host) ro.observe(host);
      scene.renderer.setAnimationLoop(frame);
    })();

    if (!window.isSecureContext) {
      xrSupported = false;
      xrReason = 'WebXR needs HTTPS (or localhost). Open this page over https:// on the headset.';
    } else if (!navigator.xr) {
      xrSupported = false;
      xrReason = "This browser doesn't support WebXR. Use the Meta Quest Browser.";
    } else {
      navigator.xr
        .isSessionSupported('immersive-vr')
        .then((ok) => {
          xrSupported = ok;
          if (!ok) xrReason = 'No VR headset found. You can still preview on this screen.';
        })
        .catch(() => {
          xrSupported = false;
          xrReason = 'WebXR is blocked on this page.';
        });
    }

    return () => {
      disposed = true;
      ro?.disconnect();
      void session?.end().catch(() => {});
      hud?.dispose();
      scene?.dispose();
      scene = null;
      sound.stopEngine();
    };
  });
</script>

<svelte:window {onkeydown} onpointerdown={() => sound.unlock()} />

<div class="ride fixed inset-0 overflow-hidden" bind:this={host}>
  <h1 class="sr-only">VR ride</h1>
  <canvas bind:this={canvas} class="absolute inset-0 block h-full w-full" aria-hidden="true"></canvas>

  {#if status === 'nogl'}
    <div class="absolute inset-0 grid place-items-center p-6">
      <div class="hud-strong hud max-w-md p-5">3D isn't available on this device.</div>
    </div>
  {:else if !inXR && (status === 'idle' || paused || game?.phase === 'over')}
    <div class="absolute inset-0 grid place-items-center bg-[color-mix(in_srgb,var(--scene-sky-bottom)_55%,transparent)] p-6">
      <div class="hud-strong hud flex w-[520px] max-w-full flex-col gap-4 p-6" data-testid="vr-lobby">
        <h2 class="font-display text-3xl font-semibold">{status === 'idle' ? 'Gatecrash VR' : paused ? 'Paused' : 'Ride over'}</h2>
        {#if status === 'idle'}
          <p class="text-base">
            {mode === 'speedrun' ? 'Speedrun' : 'Classic ride'} from the saddle. Flick the thumbstick to change lanes, pull the trigger to lock in. Your
            question sits on the dash below; the answers are on the gates.
          </p>
        {:else if paused}
          <p class="text-base">{gates} {gates === 1 ? 'gate' : 'gates'} so far.{game?.speedrun ? ' The timer is stopped.' : ''}</p>
        {/if}
        {#if xrSupported === null}
          <p class="flex items-center gap-2 text-sm text-ink-2"><Spinner /> Looking for a headset…</p>
        {:else if xrReason}
          <p class="text-sm text-ink-2" data-testid="vr-reason">{xrReason}</p>
        {/if}
        <div class="flex flex-wrap gap-2">
          {#if xrSupported}
            <button type="button" class="u-btn u-btn-primary h-11 px-5 text-base" onclick={() => void enterVR()} data-testid="enter-vr">{status === 'idle' ? 'Enter VR' : 'Back into VR'}</button>
          {/if}
          {#if status === 'idle'}
            <button type="button" class="u-btn u-btn-secondary h-11 px-4" onclick={() => void preview()} data-testid="vr-preview">Preview on this screen</button>
          {:else if paused}
            <button type="button" class="u-btn u-btn-secondary h-11 px-4" onclick={resume}>Resume here</button>
            <button type="button" class="u-btn u-btn-secondary h-11 px-4" onclick={() => void endRide()}>End ride</button>
          {:else}
            <button type="button" class="u-btn u-btn-secondary h-11 px-4" onclick={() => void startRide()}>Ride again</button>
            <button type="button" class="u-btn u-btn-secondary h-11 px-4" onclick={results}>See results</button>
          {/if}
        </div>
        {#if status === 'idle'}
          <p class="text-xs text-ink-2">Preview keys: ←/→ lane · ↑/Space lock in · Esc pause · E end (while paused) · M mute</p>
        {/if}
        <a href="/" onclick={link} class="text-sm font-medium text-accent-ink underline">Back to Garage</a>
      </div>
    </div>
  {/if}
</div>

<style>
  .ride { background: linear-gradient(var(--scene-sky-top), var(--scene-sky-bottom)); }
</style>
