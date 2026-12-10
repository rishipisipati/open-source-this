<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, unwrap, ApiError } from '../lib/api/client';
  import type { BktParams, ClassMastery, SkillDetail } from '../lib/api/types';
  import { classes } from '../lib/stores/classes.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { router } from '../lib/router.svelte';
  import { decimal } from '../lib/format';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import SortHeader from '../lib/components/SortHeader.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import MasteryCell, { bucketClass } from '../lib/components/MasteryCell.svelte';
  import TraceDrawer from '../lib/components/TraceDrawer.svelte';
  import ClassSelect from '../lib/components/ClassSelect.svelte';

  let data = $state<ClassMastery | null>(null);
  let loadError = $state(false);
  let skillId = $state<number | null>(null);
  let dir = $state<'ascending' | 'descending'>('ascending');
  let active = $state({ r: 0, c: 0 });
  let trace = $state<{ skill: { id: number; name: string; p: number | null }; student: { id: number; name: string } } | null>(null);
  let grid: HTMLTableSectionElement | null = $state(null);

  // Parameter editor (strings while typing; checked against 0..1 before sending).
  const FIELDS = [
    ['p_l0', 'P(L0)', 'Chance the skill is known before any step'],
    ['p_t', 'P(T)', 'Chance of learning it on each step'],
    ['p_g', 'P(G)', 'Chance of a correct step without knowing it'],
    ['p_s', 'P(S)', 'Chance of a slip when it is known'],
  ] as const;
  type Key = (typeof FIELDS)[number][0];
  let form = $state<Record<Key, string>>({ p_l0: '', p_t: '', p_g: '', p_s: '' });
  let fieldErr = $state<Partial<Record<Key, string>>>({});
  let formErr = $state<string | null>(null);
  let saving = $state<'save' | 'reset' | null>(null);

  const skill = $derived<SkillDetail | undefined>(data?.skills.find((s) => s.id === skillId) ?? data?.skills[0]);
  const rows = $derived(
    [...(data?.students ?? [])].sort((a, b) => (dir === 'ascending' ? 1 : -1) * a.student.name.localeCompare(b.student.name)),
  );
  const hasData = $derived(!!data && data.students.some((s) => s.cells.some((c) => c.p_l != null)));

  async function load() {
    const id = classes.selected;
    if (id == null) return;
    loadError = false;
    try {
      data = await unwrap(api.GET('/api/classes/{classId}/mastery', { params: { path: { classId: id } } }));
    } catch {
      loadError = true;
    }
  }
  onMount(() => void classes.load());
  $effect(() => {
    if (classes.selected != null) {
      data = null;
      void load();
    }
  });

  function fill(p: BktParams) {
    form = { p_l0: String(p.p_l0), p_t: String(p.p_t), p_g: String(p.p_g), p_s: String(p.p_s) };
    fieldErr = {};
    formErr = null;
  }
  // Refill the editor when the selected skill (or its saved values) change.
  let filledFor = '';
  $effect(() => {
    if (!skill) return;
    const k = `${skill.id}:${skill.updated_at}`;
    if (k !== filledFor) {
      filledFor = k;
      fill(skill.params);
    }
  });

  function cellState(p: number | null, mastered: boolean) {
    return p == null ? 'no data' : mastered ? 'mastered' : 'in progress';
  }

  async function send(p: BktParams, kind: 'save' | 'reset') {
    if (!skill || saving) return;
    saving = kind;
    formErr = null;
    try {
      await unwrap(api.PUT('/api/skills/{skillId}/params', { params: { path: { skillId: skill.id } }, body: p }));
      toasts.success('Saved. Heatmap recomputed from the step log.');
      filledFor = '';
      await load();
    } catch (e) {
      if (e instanceof ApiError && e.status === 422) {
        for (const [k] of FIELDS) {
          const m = e.fieldErrors(k)[0];
          if (m) fieldErr[k] = m;
        }
        formErr = Object.keys(fieldErr).length ? null : e.message;
      } else {
        toasts.error('Parameters not saved. The server did not answer. Try again.');
      }
    } finally {
      saving = null;
    }
  }
  function save(e: SubmitEvent) {
    e.preventDefault();
    fieldErr = {};
    const out: Partial<BktParams> = {};
    for (const [k] of FIELDS) {
      // type=number binds a number (or null when empty), so normalize before checking.
      const f: unknown = form[k];
      const raw = f == null ? '' : String(f).trim();
      const v = Number(raw);
      if (raw === '' || !Number.isFinite(v) || v < 0 || v > 1) fieldErr[k] = 'Enter a number from 0 to 1.';
      else out[k] = v;
    }
    if (Object.keys(fieldErr).length) return;
    void send(out as BktParams, 'save');
  }

  // Grid navigation over heatmap cells (roving tabindex): arrows, Home/End, Enter clicks.
  async function onGridKey(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    if (!t.dataset.row || !data) return;
    const r = Number(t.dataset.row);
    const c = Number(t.dataset.col);
    const maxR = rows.length - 1;
    const maxC = data.skills.length - 1;
    const next =
      e.key === 'ArrowRight' ? { r, c: Math.min(maxC, c + 1) }
      : e.key === 'ArrowLeft' ? { r, c: Math.max(0, c - 1) }
      : e.key === 'ArrowDown' ? { r: Math.min(maxR, r + 1), c }
      : e.key === 'ArrowUp' ? { r: Math.max(0, r - 1), c }
      : e.key === 'Home' ? { r, c: 0 }
      : e.key === 'End' ? { r, c: maxC }
      : null;
    if (!next) return;
    e.preventDefault();
    active = next;
    await tick();
    grid?.querySelector<HTMLElement>(`[data-row="${next.r}"][data-col="${next.c}"]`)?.focus();
  }
</script>

<div class="mx-auto flex w-full max-w-[1320px] flex-col gap-6 px-6 py-8">
  <div class="flex flex-wrap items-center gap-4">
    <h1 class="text-xl font-semibold">Skills report</h1>
    <ClassSelect />
  </div>

  {#if classes.error || loadError}
    <ErrorState title="Skills report did not load" message="The server did not answer. Try again." onretry={() => (classes.error ? classes.load() : load())} />
  {:else if data && !hasData}
    <div class="u-card">
      <EmptyState title="No step data yet" message="Mastery appears after students submit steps. Start the simulator on Class live.">
        {#snippet action()}<Button variant="primary" onclick={() => router.go('/class')}>Go to Class live</Button>{/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="grid items-start gap-6 min-[1100px]:grid-cols-[minmax(0,2fr)_minmax(300px,1fr)]">
      <section class="u-card min-w-0 p-4" aria-label="Heatmap">
        <div class="overflow-x-auto">
          <table class="border-separate border-spacing-0 text-left text-sm" aria-busy={data ? undefined : 'true'}>
            <caption class="sr-only">Mastery by student and skill, P(L) from 0 to 1</caption>
            {#if !data}
              <tbody><SkeletonRows rows={10} cols={9} /></tbody>
            {:else}
              <thead>
                <tr>
                  <SortHeader label="Student" active dir={dir} onsort={() => (dir = dir === 'ascending' ? 'descending' : 'ascending')} />
                  {#each data.skills as s (s.id)}
                    <th scope="col" class="w-18 px-0.5 pb-2 align-bottom text-xs font-medium">
                      <button
                        type="button"
                        class="w-18 rounded-sm px-1 py-1 text-left leading-tight {skill?.id === s.id ? 'bg-accent-soft text-accent-ink' : 'text-ink-2 hover:text-ink'}"
                        aria-pressed={skill?.id === s.id}
                        onclick={() => (skillId = s.id)}>{s.name}</button
                      >
                    </th>
                  {/each}
                </tr>
              </thead>
              <!-- svelte-ignore a11y_no_noninteractive_element_interactions (keyboard grid nav delegated from the cell buttons) -->
              <tbody bind:this={grid} onkeydown={onGridKey}>
                {#each rows as st, r (st.student.id)}
                  <tr>
                    <th scope="row" class="sticky left-0 z-[1] max-w-48 min-w-40 truncate bg-surface pr-3 text-left font-normal text-ink">{st.student.name}</th>
                    {#each data.skills as s, c (s.id)}
                      {@const cell = st.cells.find((x) => x.skill_id === s.id)}
                      <MasteryCell
                        p={cell?.p_l ?? null}
                        mastered={cell?.mastered ?? false}
                        label="{st.student.name}, {s.name}, {cell?.p_l == null ? '–' : decimal(cell.p_l)}, {cellState(cell?.p_l ?? null, cell?.mastered ?? false)}"
                        row={r}
                        col={c}
                        tabindex={active.r === r && active.c === c ? 0 : -1}
                        onclick={() => {
                          active = { r, c };
                          skillId = s.id;
                          trace = { skill: { id: s.id, name: s.name, p: cell?.p_l ?? null }, student: st.student };
                        }}
                      />
                    {/each}
                  </tr>
                {/each}
                <tr>
                  <th scope="row" class="sticky left-0 z-[1] bg-surface pr-3 pt-2 text-left font-semibold text-ink">Class average</th>
                  {#each data.skills as s (s.id)}
                    {@const cell = data.class_average.find((x) => x.skill_id === s.id)}
                    <MasteryCell p={cell?.p_l ?? null} mastered={cell?.mastered ?? false} label="Class average, {s.name}, {cell?.p_l == null ? '–' : decimal(cell.p_l)}" />
                  {/each}
                </tr>
              </tbody>
            {/if}
          </table>
        </div>
        <p class="mt-4 flex flex-wrap items-center gap-x-4 gap-y-2 text-xs text-ink-2">
          {#each ['0 to .25', '.25 to .5', '.5 to .75', '.75 to .95', '.95 and up'] as t, b (t)}
            <span class="inline-flex items-center gap-1.5"><i class="inline-block h-3 w-4 rounded-xs {bucketClass(b)}" aria-hidden="true"></i>{t}</span>
          {/each}
          <span class="inline-flex items-center gap-1.5"><i class="inline-block h-3 w-4 rounded-xs bg-surface-2" aria-hidden="true"></i>– no data</span>
        </p>
      </section>

      <section class="u-card p-6" aria-labelledby="params-h">
        {#if skill}
          <h2 id="params-h" class="text-base font-semibold">{skill.name}</h2>
          <p class="mt-1 text-sm text-ink-2">Saving replays the step log for this skill.</p>
          <form class="mt-4 flex flex-col gap-4" onsubmit={save} novalidate>
            <div class="grid grid-cols-2 gap-4">
              {#each FIELDS as [k, label, help] (k)}
                <Input
                  {label}
                  type="number"
                  step="0.01"
                  min="0"
                  max="1"
                  numeric
                  title={help}
                  bind:value={form[k]}
                  error={fieldErr[k] ?? null}
                />
              {/each}
            </div>
            {#if formErr}<p role="alert" class="text-sm text-danger-ink">{formErr}</p>{/if}
            <div class="flex flex-wrap gap-2">
              <Button type="submit" variant="primary" loading={saving === 'save'}>Save parameters</Button>
              <Button variant="ghost" loading={saving === 'reset'} onclick={() => skill && send(skill.defaults, 'reset')}>Reset to defaults</Button>
            </div>
            <p class="text-xs text-ink-2">
              Defaults: P(L0) <span class="num">{decimal(skill.defaults.p_l0)}</span>, P(T) <span class="num">{decimal(skill.defaults.p_t)}</span>,
              P(G) <span class="num">{decimal(skill.defaults.p_g)}</span>, P(S) <span class="num">{decimal(skill.defaults.p_s)}</span>.
            </p>
          </form>
        {:else}
          <h2 id="params-h" class="sr-only">Parameters</h2>
          <div class="flex flex-col gap-3" aria-hidden="true"><span class="u-skel w-1/2"></span><span class="u-skel w-full"></span></div>
        {/if}
      </section>
    </div>
  {/if}
</div>

<TraceDrawer
  skill={trace?.skill ?? null}
  studentId={trace?.student.id}
  studentName={trace?.student.name}
  onclose={() => (trace = null)}
/>
