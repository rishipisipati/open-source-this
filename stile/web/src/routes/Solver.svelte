<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api, unwrap, ApiError } from '../lib/api/client';
  import type { MasteryChange, ProblemState, WorkspaceDetail } from '../lib/api/types';
  import { router, link } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { debounce } from '../lib/debounce';
  import { pct } from '../lib/format';
  import { isTyping } from '../lib/components/rowNav';
  import Button from '../lib/components/Button.svelte';
  import SkillBar from '../lib/components/SkillBar.svelte';
  import StepLine from '../lib/components/StepLine.svelte';
  import TraceDrawer from '../lib/components/TraceDrawer.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';

  // The step solver. Every check happens in the API: the preview calls /api/parse, submit calls
  // /steps, hints call /hints. This file only renders what the server returns.
  const wsParam = $derived(Number(router.query.get('w')) || null);

  let detail = $state<WorkspaceDetail | null>(null);
  let loadError = $state(false);
  let text = $state('');
  let pending = $state<string | null>(null);
  let lastSubmitted = '';
  let preview = $state<{ display?: string; error?: string } | null>(null);
  let starting = $state(false);
  let hintBusy = $state(false);
  /** counted flag + credited skill per hint level shown on the current line (this session only). */
  let hintInfo = $state<Record<number, { counted: boolean; skill?: string }>>({});
  let deltas = $state<Record<number, number>>({});
  let announcement = $state('');
  let traceSkill = $state<{ id: number; name: string; p: number } | null>(null);
  let inputEl: HTMLInputElement | null = $state(null);
  let nextBtn: HTMLButtonElement | null = $state(null);

  const problem = $derived(detail?.problem ?? null);
  const lines = $derived(problem?.lines ?? []);
  const hints = $derived([...(problem?.hints ?? [])].sort((a, b) => a.level - b.level));
  const shownLevel = $derived(hints.reduce((m, h) => Math.max(m, h.level), 0));
  const firstOnLine = $derived(
    shownLevel === 0 && !lines.some((l) => l.line_no === problem?.next_line_no && l.verdict === 'rejected'),
  );
  const hintTitle = $derived(firstOnLine ? 'This counts as a hint' : 'This line already counted once, so this hint does not count again');
  const NEXT_LABEL: Record<number, string> = { 1: 'Show hint', 2: 'Show the action', 3: 'Show the next line' };

  async function resolveWorkspace(): Promise<number | null> {
    const list = await unwrap(api.GET('/api/workspaces'));
    const pick = list.current?.workspace_id ?? list.workspaces.find((w) => w.status === 'in_progress')?.id ?? list.workspaces[0]?.id;
    return pick ?? null;
  }

  async function load() {
    loadError = false;
    try {
      let id = wsParam;
      if (id == null) {
        id = await resolveWorkspace();
        if (id == null) {
          router.go('/workspaces', { replace: true });
          return;
        }
        loadedFor = id;
        router.setQuery({ w: String(id) });
      }
      const d = await unwrap(api.GET('/api/workspaces/{workspaceId}', { params: { path: { workspaceId: id } } }));
      detail = d;
      hintInfo = {};
      await tick();
      if (d.problem?.solved) nextBtn?.focus();
      else inputEl?.focus();
    } catch {
      loadError = true;
    }
  }

  // Load when the ?w= workspace changes; resolving a missing ?w= (setQuery) keeps the loaded one.
  let loadedFor: number | null | undefined;
  $effect(() => {
    const w = wsParam;
    const have = untrack(() => detail?.workspace.id);
    if (loadedFor !== undefined && (w === loadedFor || (w != null && w === have))) {
      loadedFor = w;
      return;
    }
    loadedFor = w;
    untrack(() => {
      detail = null;
      void load();
    });
  });

  function announce(msg: string) {
    announcement = '';
    void tick().then(() => (announcement = msg));
  }

  const timers: Record<number, ReturnType<typeof setTimeout>> = {};
  function applyMastery(changes: MasteryChange[]): string {
    if (!detail) return '';
    const said: string[] = [];
    for (const c of changes) {
      const s = detail.skills.find((x) => x.skill.id === c.skill.id);
      if (!s) continue;
      s.p_l = c.after;
      s.mastered = c.mastered;
      const d = pct(c.after) - pct(c.before);
      deltas[c.skill.id] = d;
      clearTimeout(timers[c.skill.id]);
      timers[c.skill.id] = setTimeout(() => delete deltas[c.skill.id], 3000);
      if (d !== 0) said.push(`${c.skill.name} ${d > 0 ? 'up' : 'down'} ${Math.abs(d)}, now ${pct(c.after)} percent.`);
    }
    return said.join(' ');
  }

  // Live preview: the server echoes the typed line (never evaluated here).
  let parseSeq = 0;
  const runParse = debounce(async (t: string) => {
    const my = ++parseSeq;
    try {
      const r = await unwrap(api.POST('/api/parse', { body: { text: t } }));
      if (my !== parseSeq) return;
      preview = r.ok ? { display: r.display } : { error: r.error?.message ?? 'That line does not read as an equation.' };
    } catch {
      if (my === parseSeq) preview = null;
    }
  }, 150);
  function oninput() {
    const t = text.trim();
    if (!t) {
      runParse.cancel();
      parseSeq++;
      preview = null;
      return;
    }
    runParse(t.slice(0, 200));
  }

  async function submit() {
    const p = problem;
    const t = text.trim();
    if (!p || p.solved || pending != null || !t) return;
    pending = t;
    try {
      const r = await unwrap(
        api.POST('/api/problems/{problemId}/steps', { params: { path: { problemId: p.id } }, body: { line_no: p.next_line_no, text: t } }),
      );
      lastSubmitted = t;
      p.lines = [...p.lines, r.step];
      p.next_line_no = r.next_line_no;
      p.solved = r.solved;
      p.next_reason = r.next_reason;
      const moved = applyMastery(r.mastery);
      if (r.step.verdict === 'accepted') {
        p.hints = [];
        hintInfo = {};
        text = '';
        preview = null;
        const name = (r.step.step_name ?? 'step').toLowerCase();
        const solvedMsg = r.solved ? `${name === 'solved' ? '' : ' Problem solved.'}${r.next_reason ? ` Next: ${r.next_reason}` : ''}` : '';
        announce(`Line ${r.step.line_no} accepted: ${name}.${solvedMsg} ${moved}`.trim());
        await tick();
        if (r.solved) nextBtn?.focus();
      } else {
        announce(`Line ${r.step.line_no} not accepted. ${r.step.message ?? ''} ${moved}`.trim());
        inputEl?.select();
      }
    } catch (e) {
      if (e instanceof ApiError && e.status === 422) {
        const overflow = e.problem?.type?.endsWith('/overflow');
        const msg = overflow ? 'That number is too large to check.' : (e.fieldErrors('text')[0] ?? e.message);
        preview = { error: msg };
        announce(msg);
      } else if (e instanceof ApiError && e.status === 409) {
        toasts.info('This problem changed in another tab. It has been reloaded.');
        await load();
      } else {
        toasts.error('Step not checked. The server did not answer, your line is still here.');
      }
    } finally {
      pending = null;
    }
  }

  async function hint() {
    const p = problem;
    if (!p || p.solved || hintBusy || shownLevel >= 3) return;
    const level = shownLevel + 1;
    hintBusy = true;
    try {
      const r = await unwrap(api.POST('/api/problems/{problemId}/hints', { params: { path: { problemId: p.id } }, body: { level } }));
      p.hints = [...p.hints.filter((h) => h.level !== r.level), { level: r.level, text: r.text }];
      hintInfo[r.level] = { counted: r.counted, skill: r.mastery[0]?.skill.name };
      const moved = applyMastery(r.mastery);
      announce(`Hint ${r.level} of ${r.of}. ${r.text} ${moved}`.trim());
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) await load();
      else toasts.error('Hint did not load. Try again.');
    } finally {
      hintBusy = false;
      inputEl?.focus();
    }
  }

  async function nextProblem() {
    if (!detail || starting) return;
    starting = true;
    try {
      const np: ProblemState = await unwrap(
        api.POST('/api/workspaces/{workspaceId}/problems', { params: { path: { workspaceId: detail.workspace.id } } }),
      );
      detail.problem = np;
      hintInfo = {};
      text = '';
      preview = null;
      lastSubmitted = '';
      announce(`New problem: ${np.equation.display}`);
      await tick();
      inputEl?.focus();
    } catch (e) {
      toasts.error(e instanceof ApiError && e.status === 409 ? 'This workspace has no problem templates yet. Ask your teacher.' : 'Problem did not load. Try again.');
    } finally {
      starting = false;
    }
  }

  function onInputKey(e: KeyboardEvent) {
    if (e.key === 'Enter') {
      e.preventDefault();
      void submit();
    } else if (e.key === '?' || e.key === 'h') {
      e.preventDefault();
      void hint();
    } else if (e.key === 'Escape') {
      text = '';
      oninput();
    } else if (e.key === 'ArrowUp' && lastSubmitted) {
      e.preventDefault();
      text = lastSubmitted;
      oninput();
    }
  }

  function onWindowKey(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e)) return;
    if (document.querySelector('[aria-modal="true"], [role="dialog"]')) return;
    if ((e.key === '?' || e.key === 'h') && problem && !problem.solved) {
      e.preventDefault();
      void hint();
    } else if (e.key === 'n' && problem?.solved) {
      e.preventDefault();
      void nextProblem();
    }
  }

  onMount(() => () => {
    runParse.cancel();
    Object.values(timers).forEach(clearTimeout);
  });
</script>

<svelte:window onkeydown={onWindowKey} />

<div class="mx-auto grid w-full max-w-[1120px] gap-8 px-6 py-8 min-[900px]:grid-cols-[minmax(0,720px)_320px]">
  <div class="flex min-w-0 flex-col gap-6">
    <div class="flex items-baseline justify-between gap-4">
      <h1 class="text-sm font-normal text-ink-2">
        {#if detail}{detail.workspace.name}{:else}<span class="sr-only">Solver</span><Skeleton width="160px" />{/if}
      </h1>
      <a href="/workspaces" onclick={link} class="rounded-sm text-sm text-accent-ink underline underline-offset-2 hover:text-ink">All workspaces</a>
    </div>

    {#if loadError}
      <ErrorState title="Workspace did not load" message="The server did not answer. Try again." onretry={load} />
    {:else if !detail}
      <div class="flex flex-col gap-6" aria-busy="true" aria-label="Loading problem">
        <div class="u-card flex flex-col gap-4 p-8" aria-hidden="true"><Skeleton width="80px" /><Skeleton width="55%" height={28} /></div>
        <div class="u-card flex flex-col gap-6 p-6" aria-hidden="true"><Skeleton width="45%" height={20} /><Skeleton width="38%" height={20} /></div>
      </div>
    {:else if !problem}
      <div class="u-card flex flex-col items-center px-6 py-16">
        <Button variant="primary" size="lg" loading={starting} onclick={nextProblem}>Start first problem</Button>
      </div>
    {:else}
      <section class="u-card px-8 py-6" aria-labelledby="problem-h">
        <h2 id="problem-h" class="text-sm text-ink-2">Solve for x</h2>
        <p class="u-eq-lg mt-2 text-ink">{problem.equation.display}</p>
      </section>

      <ol class="u-card overflow-hidden" aria-label="Your steps">
        <StepLine display={problem.equation.display} kind="given" />
        {#each lines as l, i (l.id)}
          {@const current = l.verdict === 'rejected' && i === lines.length - 1 && pending == null}
          <StepLine
            display={l.display}
            kind={l.verdict === 'accepted' ? 'accepted' : current ? 'rejected' : 'history'}
            label={l.step_name ?? ''}
            message={l.message ?? ''}
            explain={l.explain?.text ?? ''}
          />
        {/each}
        {#if pending != null}
          <StepLine display={preview?.display ?? pending} kind="pending" />
        {/if}
      </ol>

      {#if problem.solved}
        <section class="u-card flex flex-wrap items-center justify-between gap-4 px-8 py-6" aria-labelledby="solved-h">
          <div>
            <h2 id="solved-h" class="text-base font-semibold">Solved</h2>
            {#if problem.next_reason}<p class="mt-1 text-sm text-ink-2">Next: {problem.next_reason}</p>{/if}
          </div>
          <Button variant="primary" size="lg" bind:el={nextBtn} loading={starting} onclick={nextProblem} aria-keyshortcuts="n">
            Next problem <kbd class="u-kbd u-kbd-inv" aria-hidden="true">n</kbd>
          </Button>
        </section>
      {:else}
        <section class="u-card flex flex-col gap-2 px-8 py-6" aria-label="Next line">
          <div class="flex flex-wrap items-center gap-3">
            <input
              bind:this={inputEl}
              bind:value={text}
              {oninput}
              onkeydown={onInputKey}
              class="u-eq h-14 min-w-0 flex-1 rounded-md border border-line-strong bg-surface px-4 text-ink placeholder:text-ink-3 focus-visible:border-focus"
              aria-label="Next line of your solution"
              aria-describedby="preview-line"
              placeholder="x = 5"
              autocomplete="off"
              autocapitalize="off"
              spellcheck="false"
              maxlength={200}
            />
            <Button variant="primary" size="lg" onclick={submit} aria-keyshortcuts="Enter" disabled={!text.trim()}>
              Submit step <kbd class="u-kbd u-kbd-inv" aria-hidden="true">Enter</kbd>
            </Button>
            <Button size="lg" onclick={hint} loading={hintBusy} disabled={shownLevel >= 3} title={shownLevel === 2 ? hintTitle : undefined} aria-keyshortcuts="?">
              {shownLevel === 2 ? 'Show the next line' : 'Show hint'} <kbd class="u-kbd" aria-hidden="true">?</kbd>
            </Button>
          </div>
          <p id="preview-line" class="flex min-h-8 items-center gap-3 text-sm" aria-live="off">
            <span class="text-ink-3">Preview</span>
            {#if preview?.error}
              <span class="text-danger-ink">{preview.error}</span>
            {:else if preview?.display}
              <span class="num text-base text-ink">{preview.display}</span>
            {/if}
          </p>
        </section>

        {#if hints.length}
          <section class="flex flex-col gap-4 rounded-lg border border-line bg-surface-2 px-8 py-6" aria-label="Hints">
            {#each hints as h (h.level)}
              {@const info = hintInfo[h.level]}
              <div>
                <p class="text-xs font-medium text-ink-3">Hint {h.level} of 3</p>
                <p class="mt-1 text-base text-ink {h.level === 3 ? 'num' : ''}">{h.text}</p>
                {#if info}
                  <p class="mt-1 text-xs text-ink-2">
                    {info.counted ? `Counted as a miss for ${info.skill ?? 'this step'}.` : 'Not counted: this line already had a try or a hint.'}
                  </p>
                {/if}
              </div>
            {/each}
            {#if shownLevel < 3}
              <div>
                <Button onclick={hint} loading={hintBusy} title={shownLevel === 2 ? hintTitle : undefined}>{NEXT_LABEL[shownLevel + 1]}</Button>
              </div>
            {/if}
          </section>
        {/if}
      {/if}
    {/if}
  </div>

  <aside class="u-card h-fit p-6" aria-labelledby="skills-h">
    <h2 id="skills-h" class="mb-3 text-base font-semibold">Skills</h2>
    {#if detail}
      <div class="-mx-2 flex flex-col gap-1">
        {#each detail.skills as s (s.skill.id)}
          <SkillBar
            name={s.skill.name}
            p={s.p_l}
            mastered={s.mastered}
            delta={deltas[s.skill.id] ?? null}
            onclick={() => (traceSkill = { id: s.skill.id, name: s.skill.name, p: s.p_l })}
          />
        {/each}
      </div>
      <p class="mt-4 text-xs text-ink-2">Mastered when every skill reaches 95%.</p>
    {:else}
      <div class="flex flex-col gap-5" aria-hidden="true">
        {#each [0, 1, 2, 3] as i (i)}<div class="flex flex-col gap-2"><Skeleton width="60%" /><Skeleton width="100%" height={8} /></div>{/each}
      </div>
    {/if}
  </aside>
</div>

<div class="sr-only" role="status" aria-live="polite" aria-atomic="true">{announcement}</div>

<TraceDrawer skill={traceSkill} onclose={() => (traceSkill = null)} />
