<script lang="ts">
  import { api, ApiError, unwrap } from '../lib/api/client';
  import type { SessionState, StudentDetail, TestKind, Trace, TraceStep } from '../lib/api/types';
  import Button from '../lib/components/Button.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import Stones from '../lib/components/Stones.svelte';
  import TracePanel, { type Speed } from '../lib/components/TracePanel.svelte';
  import Visual from '../lib/components/Visual.svelte';
  import { gradeLabel, gradeName } from '../lib/format';
  import { navigate, query } from '../lib/router.svelte';
  import { hasModifier, isTyping } from '../lib/shortcuts';
  import { toast } from '../lib/toast.svelte';

  let { sessionId }: { sessionId: string | null } = $props();

  const q = query();
  const studentParam = q.get('student');
  const kindParam: TestKind = q.get('kind') === 'probe' ? 'probe' : 'screening';

  type Phase = 'loading' | 'prestart' | 'active' | 'error' | 'gone';
  let phase = $state<Phase>('loading');
  let fatal = $state<string | null>(null);
  let student = $state<{ id: string; first_name: string; last_name: string; grade: number } | null>(null);
  let kind = $state<TestKind>(kindParam);
  let s = $state<SessionState | null>(null);
  let selected = $state<number | null>(null);
  let pending = $state(false);
  let showPending = $state(false);
  let slow = $state(false);
  let starting = $state(false);
  let paused = $state(false);
  let liveMsg = $state('');

  // trace + simulator (teacher)
  let traceOpen = $state(q.get('sim') === '1');
  let trace = $state<Trace | null>(null);
  let steps = $state<TraceStep[]>([]);
  let traceLoading = $state(false);
  let traceError = $state(false);
  let trueTheta = $state(0.5);
  let speed = $state<Speed>('2');
  let running = $state(false);
  let simBusy = $state(false);
  let highlight = $state<number | null>(null);

  const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

  // ---------- load ----------
  async function init() {
    if (sessionId) {
      await resync(true);
    } else if (studentParam) {
      try {
        const d: StudentDetail = await unwrap(api.GET('/api/v1/students/{studentId}', { params: { path: { studentId: studentParam } } }));
        student = d.student;
        phase = 'prestart';
      } catch (e) {
        if (!(e instanceof ApiError && e.status === 401)) {
          fatal = 'Could not load this student. Go back and try again.';
          phase = 'gone';
        }
      }
    } else {
      fatal = 'No student was chosen for this test.';
      phase = 'gone';
    }
  }
  $effect(() => {
    void init();
  });
  $effect(() => {
    document.title = `${student ? `${student.first_name} · ` : ''}Test · Cairn`;
  });

  async function resync(first = false) {
    if (!sessionId) return;
    try {
      const res = await unwrap(api.GET('/api/v1/test-sessions/{sessionId}', { params: { path: { sessionId } } }));
      applyState(res);
      student = res.student;
      kind = res.kind;
      phase = res.status === 'abandoned' ? 'gone' : 'active';
      if (res.status === 'abandoned') fatal = 'This test was closed. Start a new one from the student page.';
      if (traceOpen && (first || !trace)) void loadTrace();
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) return;
      if (e instanceof ApiError && e.status === 404) {
        fatal = 'Could not find this test.';
        phase = 'gone';
      } else phase = 'error';
    }
  }

  function mergeSteps(newSteps: TraceStep[] | undefined) {
    if (!newSteps?.length) return;
    const bySeq = new Map(steps.map((x) => [x.seq, x]));
    for (const st of newSteps) bySeq.set(st.seq, st);
    steps = [...bySeq.values()].sort((a, b) => a.seq - b.seq);
  }

  function applyState(res: SessionState) {
    const itemChanged = res.item?.id !== s?.item?.id;
    mergeSteps(res.steps);
    s = res;
    if (itemChanged) selected = null;
    liveMsg = res.status === 'in_progress' ? `Question ${res.items_answered + 1}` : 'All done.';
    if (res.status === 'completed' && traceOpen) void loadTrace();
  }

  async function loadTrace() {
    const id = s?.id ?? sessionId;
    if (!id) return;
    traceLoading = true;
    traceError = false;
    try {
      const t = await unwrap(api.GET('/api/v1/test-sessions/{sessionId}/trace', { params: { path: { sessionId: id } } }));
      trace = t;
      mergeSteps(t.steps);
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 401)) traceError = true;
    } finally {
      traceLoading = false;
    }
  }

  // ---------- start ----------
  async function start(sim: boolean, restart = false) {
    if (!student || starting) return;
    starting = true;
    fatal = null;
    try {
      const res = await unwrap(api.POST('/api/v1/test-sessions', { body: { student_id: student.id, kind, ...(restart ? { restart: true } : {}) } }));
      if (res.id === sessionId) {
        steps = [];
        trace = null;
        applyState(res);
        if (traceOpen) void loadTrace();
      } else {
        navigate(`/test/${res.id}${sim ? '?sim=1' : ''}`, { replace: true });
      }
    } catch (e) {
      if (e instanceof ApiError && e.slug === 'no-open-window') fatal = 'No screening window is open. Start a probe instead, or ask your administrator to open a window.';
      else if (!(e instanceof ApiError && e.status === 401)) fatal = 'Could not start the test. Try again.';
    } finally {
      starting = false;
    }
  }

  // ---------- answer ----------
  const simLocked = $derived(running || simBusy || s?.answer_mode === 'simulated');
  async function submit() {
    if (!s?.item || selected === null || pending || paused || simLocked || s.status !== 'in_progress') return;
    pending = true;
    const tPending = setTimeout(() => (showPending = true), 150);
    const tSlow = setTimeout(() => (slow = true), 3000);
    try {
      const res = await unwrap(
        api.POST('/api/v1/test-sessions/{sessionId}/responses', {
          params: { path: { sessionId: s.id }, query: traceOpen ? { include: 'trace' } : {} },
          body: { seq: s.next_seq, item_id: s.item.id, choice_index: selected },
        }),
      );
      applyState(res);
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) await resync();
      else if (!(e instanceof ApiError && e.status === 401)) phase = 'error';
    } finally {
      clearTimeout(tPending);
      clearTimeout(tSlow);
      pending = false;
      showPending = false;
      slow = false;
    }
  }
  async function retry() {
    phase = 'loading';
    await resync();
  }

  // ---------- simulate ----------
  const simAllowed = $derived(!!s && s.status === 'in_progress' && s.answer_mode !== 'live' && !paused);
  const simBlockedReason = $derived(
    s?.answer_mode === 'live' ? 'Simulation is available at the start of a new test.' : s && s.status !== 'in_progress' ? 'This test is finished.' : null,
  );
  function simError(e: unknown) {
    running = false;
    highlight = null;
    if (e instanceof ApiError && e.status === 401) return;
    if (e instanceof ApiError && e.slug === 'mode-conflict') toast('This test already has live answers, so it cannot be simulated.', { kind: 'error' });
    else if (e instanceof ApiError && e.status === 409) void resync();
    else toast('Simulation stopped: could not reach the server.', { kind: 'error' });
  }
  async function simStepOnce(): Promise<boolean> {
    const cur = s;
    if (!cur?.item || !simAllowed) return false;
    simBusy = true;
    try {
      const res = await unwrap(api.POST('/api/v1/test-sessions/{sessionId}/simulate', { params: { path: { sessionId: cur.id } }, body: { true_theta: trueTheta, mode: 'step' } }));
      const st = res.steps?.find((x) => x.item_id === cur.item?.id) ?? res.steps?.[0];
      if (st && speed !== 'instant') {
        highlight = st.choice_index;
        await sleep(400 / Number(speed));
      }
      highlight = null;
      applyState(res);
      return res.status === 'in_progress';
    } catch (e) {
      simError(e);
      return false;
    } finally {
      simBusy = false;
    }
  }
  async function simStep() {
    if (!running && !simBusy) await simStepOnce();
  }
  async function simRun() {
    if (running) {
      running = false;
      return;
    }
    if (!simAllowed || !s) return;
    if (speed === 'instant') {
      simBusy = true;
      try {
        const res = await unwrap(api.POST('/api/v1/test-sessions/{sessionId}/simulate', { params: { path: { sessionId: s.id } }, body: { true_theta: trueTheta, mode: 'run' } }));
        applyState(res);
      } catch (e) {
        simError(e);
      } finally {
        simBusy = false;
      }
      return;
    }
    running = true;
    while (running) {
      const more = await simStepOnce();
      if (!more || !running) break;
      await sleep(900 / Number(speed));
    }
    running = false;
  }
  async function simReset() {
    running = false;
    await start(true, true);
  }

  function toggleTrace() {
    traceOpen = !traceOpen;
    if (traceOpen && !trace) void loadTrace();
    if (!traceOpen) running = false;
  }
  function finish() {
    if (s) navigate(`/results/${s.id}`);
  }

  // ---------- keyboard ----------
  let choiceEls: HTMLButtonElement[] = $state([]);
  function choose(i: number, focus = false) {
    if (simLocked || paused || pending || !s?.item) return;
    selected = i;
    if (focus) choiceEls[i]?.focus();
  }
  function onChoiceKey(e: KeyboardEvent, i: number) {
    let n = -1;
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') n = (i + 1) % 4;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') n = (i + 3) % 4;
    if (n >= 0) {
      e.preventDefault();
      choose(n, true);
    }
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || isTyping(e) || hasModifier(e)) return;
    const target = e.target as HTMLElement;
    const onChoice = target.getAttribute?.('role') === 'radio' && target.dataset.choice !== undefined;
    const onOtherControl = !onChoice && !!target.closest?.('button, a, input, [role="radio"]');
    const k = e.key;
    if (k === 'Escape' && traceOpen) {
      e.preventDefault();
      toggleTrace();
      return;
    }
    if (phase === 'prestart') {
      if (k === 'Enter' && !onOtherControl) {
        e.preventDefault();
        void start(false);
      }
      return;
    }
    if (phase === 'error') {
      if (k === 'r') {
        e.preventDefault();
        void retry();
      }
      return;
    }
    if (phase !== 'active' || !s) return;
    if (k === 't') {
      e.preventDefault();
      toggleTrace();
      return;
    }
    if (s.status !== 'in_progress') {
      if (k === 'Enter' && !onOtherControl) {
        e.preventDefault();
        finish();
      }
      return;
    }
    if (k === 'p') {
      e.preventDefault();
      paused = !paused;
      if (paused) running = false;
      return;
    }
    if (paused) return;
    if (traceOpen && k === 's') {
      e.preventDefault();
      void simStep();
      return;
    }
    if (traceOpen && k === 'r') {
      e.preventDefault();
      void simRun();
      return;
    }
    if (k >= '1' && k <= '4') {
      e.preventDefault();
      choose(Number(k) - 1, onChoice);
      return;
    }
    if (k === 'Enter' && !onOtherControl) {
      e.preventDefault();
      void submit();
    }
  }

  const answered = $derived(s?.items_answered ?? 0);
  const stopped = $derived(s?.status === 'completed' && trace?.stop ? { message: trace.stop.message } : null);
  const headerLabel = $derived(student ? `${student.first_name} ${student.last_name.slice(0, 1)}. · ${gradeName(student.grade)} ${kind}` : '');
</script>

<svelte:window {onkeydown} />

<div class="flex h-dvh overflow-hidden bg-bg">
  <div class="flex min-w-0 flex-1 flex-col">
    <header class="flex h-14 shrink-0 items-center gap-4 px-6 pt-2">
      <a href={student ? `/students/${student.id}` : '/classes'} class="flex items-center gap-2" aria-label="Cairn, back to {student ? student.first_name : 'class'}">
        <Stones size={26} />
        <span class="font-display text-xl font-extrabold">Cairn</span>
      </a>
      {#if student}<span class="hidden truncate text-muted md:inline">{headerLabel}</span>{/if}
      <div class="flex flex-1 items-center justify-center gap-3">
        {#if phase === 'active' && s}
          <ol class="flex items-center gap-1.5" aria-label="{answered} questions answered">
            {#each Array(Math.min(answered, 29)) as _, i (i)}<li class="h-3 w-4 rounded-pill bg-accent" aria-hidden="true"></li>{/each}
            {#if s.status === 'in_progress'}<li class="h-4 w-5 rounded-sm bg-accent ring-3 ring-accent-soft {showPending ? 'stone-pulse' : ''}" aria-hidden="true"></li>{/if}
          </ol>
          {#if s.status === 'in_progress'}<span class="font-display text-lg font-semibold text-muted">Question {answered + 1}</span>{/if}
        {/if}
      </div>
      {#if phase === 'active' && s}
        <div class="flex items-center gap-2">
          {#if s.answer_mode === 'simulated'}<span class="hidden text-xs text-muted lg:inline">Simulated student</span>{/if}
          <Button kbd="T" pressed={traceOpen} onclick={toggleTrace}>Ability trace</Button>
          {#if s.status === 'in_progress'}<Button kbd="P" pressed={paused} onclick={() => { paused = !paused; if (paused) running = false; }}>{paused ? 'Resume' : 'Pause'}</Button>{/if}
        </div>
      {/if}
    </header>

    <main id="main" tabindex="-1" class="relative flex min-h-0 flex-1 flex-col items-center overflow-y-auto px-6 pb-10 focus:outline-none">
      <p class="sr-only" aria-live="polite">{liveMsg}</p>
      {#if phase === 'loading'}
        <div class="m-auto flex flex-col items-center gap-4" aria-busy="true"><h1 class="sr-only">Loading test</h1><Stones size={56} class="stone-pulse" /></div>
      {:else if phase === 'gone'}
        <div class="m-auto flex max-w-lg flex-col items-center gap-4 text-center">
          <h1 class="font-display text-2xl font-extrabold">{fatal}</h1>
          <a class="link" href={student ? `/students/${student.id}` : '/classes'}>Back to {student ? student.first_name : 'class overview'}</a>
        </div>
      {:else if phase === 'error'}
        <div class="m-auto flex max-w-xl flex-col items-center gap-6 text-center" role="alert">
          <Stones size={56} />
          <h1 class="font-display text-3xl font-extrabold">We lost the connection. Your answers are saved. Ask your teacher for help.</h1>
          <Button kbd="R" onclick={retry}>Retry</Button>
        </div>
      {:else if phase === 'prestart' && student}
        <div class="m-auto flex flex-col items-center gap-8 text-center">
          <Stones size={64} />
          <h1 class="font-display text-stem font-extrabold">Ready, {student.first_name}?</h1>
          {#if fatal}<p role="alert" class="max-w-md rounded-md bg-danger-soft px-4 py-3 text-sm">{fatal}</p>{/if}
          <Button variant="primary" size="lg" kbd="Enter" loading={starting} onclick={() => start(false)} data-autofocus>Start</Button>
          <div class="flex flex-col items-center gap-2 border-t border-border pt-6">
            <p class="text-sm text-muted">For teachers</p>
            <Button onclick={() => { traceOpen = true; void start(true); }} disabled={starting}>Start simulated test</Button>
            <a class="link mt-2 text-sm" href="/students/{student.id}">Back to {student.first_name}</a>
          </div>
        </div>
      {:else if phase === 'active' && s}
        {#if s.status !== 'in_progress'}
          <div class="fade-in m-auto flex flex-col items-center gap-8 text-center">
            <Stones size={72} />
            <h1 class="font-display text-stem font-extrabold">All done. Great work.</h1>
            <Button variant="primary" size="lg" kbd="Enter" onclick={finish}>Finish</Button>
          </div>
        {:else if showPending}
          <div class="m-auto flex flex-col items-center gap-4" aria-busy="true">
            <h1 class="sr-only">Question {answered + 1}</h1>
            <Stones size={56} class="stone-pulse" />
            {#if slow}<p class="font-display text-xl font-semibold text-muted">Getting your next question…</p>{/if}
          </div>
        {:else if s.item}
          {@const item = s.item}
          {#key item.id}
            <div class="fade-in my-auto flex w-full max-w-176 flex-col items-center gap-8 py-8">
              <h1 id="stem" class="text-center font-display text-stem font-bold text-balance">{item.stem}</h1>
              {#if item.visual}<Visual visual={item.visual} />{/if}
              <div role="radiogroup" aria-labelledby="stem" class="grid w-full grid-cols-1 gap-4 sm:grid-cols-2">
                {#each item.choices as c, i (i)}
                  {@const on = selected === i || highlight === i}
                  <button
                    bind:this={choiceEls[i]}
                    type="button"
                    role="radio"
                    data-choice={i}
                    aria-checked={on}
                    aria-keyshortcuts={String(i + 1)}
                    aria-disabled={simLocked || paused ? 'true' : undefined}
                    tabindex={(selected ?? 0) === i ? 0 : -1}
                    class="flex min-h-18 items-center gap-4 rounded-xl border-3 px-5 py-3 text-left transition-colors duration-200 {on
                      ? 'border-accent bg-accent-soft'
                      : 'border-border-strong bg-surface hover:border-accent focus-visible:border-accent'} {simLocked ? 'cursor-default' : ''}"
                    onclick={() => choose(i)}
                    onkeydown={(e) => onChoiceKey(e, i)}
                  >
                    <span class="flex size-8 shrink-0 items-center justify-center rounded-sm text-sm font-bold {on ? 'bg-accent text-on-accent' : 'bg-bg-sunk text-muted'}" aria-hidden="true">{i + 1}</span>
                    <span class="flex-1 font-display text-choice font-bold">{c}</span>
                    {#if on}<Icon name="check" size={28} class="text-accent" />{/if}
                  </button>
                {/each}
              </div>
              <Button variant="primary" size="lg" kbd="Enter" disabled={selected === null || simLocked || pending} onclick={submit}>Next</Button>
            </div>
          {/key}
        {/if}
        {#if paused}
          <div class="absolute inset-0 z-10 flex flex-col items-center justify-center gap-6 bg-bg" role="dialog" aria-modal="false" aria-labelledby="paused-h">
            <Stones size={56} />
            <h2 id="paused-h" class="font-display text-3xl font-extrabold">Paused</h2>
            <Button variant="primary" size="lg" kbd="P" onclick={() => (paused = false)}>Resume</Button>
          </div>
        {/if}
      {/if}
    </main>
  </div>

  {#if traceOpen && phase === 'active' && s && student}
    <TracePanel
      {trace}
      {steps}
      loading={traceLoading}
      error={traceError}
      gradeLabel={gradeLabel(student.grade)}
      {stopped}
      {simAllowed}
      {simBlockedReason}
      {running}
      busy={simBusy}
      bind:trueTheta
      bind:speed
      onclose={toggleTrace}
      onretry={loadTrace}
      onstep={simStep}
      onrun={simRun}
      onreset={simReset}
      onresult={finish}
    />
  {/if}
</div>
