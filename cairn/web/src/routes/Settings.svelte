<script lang="ts">
  import { api, ApiError, isAbort, unwrap } from '../lib/api/client';
  import type { DecisionRuleParams, Settings, TierCut, TierCutPreview } from '../lib/api/types';
  import Banner from '../lib/components/Banner.svelte';
  import Button from '../lib/components/Button.svelte';
  import ConfirmModal from '../lib/components/ConfirmModal.svelte';
  import Input from '../lib/components/Input.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import TierGlyph from '../lib/components/TierGlyph.svelte';
  import { fmtDate, gradeName, plural, SEASON_LABEL, TIER_LABEL } from '../lib/format';
  import { dialogOpen } from '../lib/shortcuts';
  import { toast } from '../lib/toast.svelte';

  interface Draft {
    windows: { id: string; name: string; start_date: string; end_date: string }[];
    tier_cuts: TierCut[];
    decision_rule: DecisionRuleParams;
  }
  const SEASONS = ['fall', 'winter', 'spring'] as const;
  const ORDER_MSG = 'Cut scores must be in order: On Track ≥ Watch ≥ Support.';

  let settings = $state<Settings | null>(null);
  let draft = $state<Draft | null>(null);
  let loading = $state(true);
  let loadError = $state(false);
  let saveError = $state<string | null>(null);
  let stale = $state(false);
  let serverErrors = $state<Record<string, string[]>>({});
  let saving = $state(false);
  let tab = $state<'windows' | 'cuts' | 'rule'>('windows');
  let confirmDiscard = $state(false);

  function toDraft(s: Settings): Draft {
    const order = (c: TierCut) => c.grade * 3 + SEASONS.indexOf(c.season);
    return {
      windows: s.windows.map((w) => ({ id: w.id, name: w.name, start_date: w.start_date, end_date: w.end_date })),
      tier_cuts: [...s.tier_cuts].sort((a, b) => order(a) - order(b)).map((c) => ({ ...c })),
      decision_rule: { ...s.decision_rule },
    };
  }
  async function load() {
    loading = true;
    loadError = false;
    try {
      settings = await unwrap(api.GET('/api/v1/settings'));
      draft = toDraft(settings);
      stale = false;
      saveError = null;
      serverErrors = {};
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 401)) loadError = true;
    } finally {
      loading = false;
    }
  }
  $effect(() => {
    void load();
  });
  $effect(() => {
    document.title = 'Settings · Cairn';
  });

  const editable = $derived(settings?.editable ?? false);
  const baseline = $derived(settings ? JSON.stringify(toDraft(settings)) : '');
  const dirty = $derived(!!draft && JSON.stringify(draft) !== baseline);

  // ---------- validation (UX only; the API validates authoritatively) ----------
  const cutErrors = $derived(
    (draft?.tier_cuts ?? []).map((c) => {
      const vals = [c.on_track_min, c.watch_min, c.support_min];
      if (vals.some((v) => typeof v !== 'number' || !Number.isInteger(v) || v < 1 || v > 99)) return 'Use whole percentiles from 1 to 99.';
      if (!(c.on_track_min > c.watch_min && c.watch_min > c.support_min)) return ORDER_MSG;
      return null;
    }),
  );
  const windowErrors = $derived.by(() => {
    const ws = draft?.windows ?? [];
    const errs: (string | null)[] = ws.map((w) => (!w.name.trim() ? 'Name the window.' : !w.start_date || !w.end_date ? 'Choose both dates.' : w.start_date > w.end_date ? 'The end date must be after the start date.' : null));
    const sorted = ws.map((w, i) => ({ ...w, i })).sort((a, b) => a.start_date.localeCompare(b.start_date));
    for (let k = 1; k < sorted.length; k++) {
      const prev = sorted[k - 1];
      const cur = sorted[k];
      if (prev && cur && cur.start_date <= prev.end_date && !errs[cur.i]) errs[cur.i] = `Overlaps ${prev.name}. Windows cannot overlap.`;
    }
    return errs;
  });
  const ruleErrors = $derived.by(() => {
    const r = draft?.decision_rule;
    if (!r) return {} as Record<string, string>;
    const e: Record<string, string> = {};
    if (!Number.isInteger(r.consecutive_points) || r.consecutive_points < 3 || r.consecutive_points > 6) e.k = 'Use 3 to 6.';
    if (!Number.isInteger(r.min_probes_for_trend) || r.min_probes_for_trend < 4 || r.min_probes_for_trend > 12) e.m = 'Use 4 to 12.';
    if (typeof r.slope_tolerance !== 'number' || r.slope_tolerance < 0 || r.slope_tolerance > 5) e.tol = 'Use 0 to 5.';
    return e;
  });
  const valid = $derived(cutErrors.every((x) => !x) && windowErrors.every((x) => !x) && Object.keys(ruleErrors).length === 0);
  const tabErrors = $derived({ windows: windowErrors.some(Boolean), cuts: cutErrors.some(Boolean), rule: Object.keys(ruleErrors).length > 0 });
  function serverErr(path: string): string | undefined {
    return serverErrors[path]?.[0];
  }

  // ---------- tier-cut live preview (API, debounced 150 ms, aborts the previous call) ----------
  let preview = $state<TierCutPreview | null>(null);
  let previewState = $state<'idle' | 'loading' | 'error'>('idle');
  const changedCuts = $derived.by(() => {
    if (!settings || !draft) return [] as TierCut[];
    const saved = new Map(settings.tier_cuts.map((c) => [`${c.grade}-${c.season}`, c]));
    return draft.tier_cuts.filter((c) => {
      const o = saved.get(`${c.grade}-${c.season}`);
      return !o || o.on_track_min !== c.on_track_min || o.watch_min !== c.watch_min || o.support_min !== c.support_min;
    });
  });
  $effect(() => {
    if (!editable) return;
    const rows = changedCuts.map((c) => ({ ...c }));
    const ok = cutErrors.every((x) => !x);
    if (rows.length === 0 || !ok) {
      preview = null;
      previewState = 'idle';
      return;
    }
    const ctrl = new AbortController();
    previewState = 'loading';
    const timer = setTimeout(async () => {
      try {
        preview = await unwrap(api.POST('/api/v1/settings/tier-cuts/preview', { body: { tier_cuts: rows }, signal: ctrl.signal }));
        previewState = 'idle';
      } catch (e) {
        if (isAbort(e)) return;
        previewState = 'error';
      }
    }, 150);
    return () => {
      clearTimeout(timer);
      ctrl.abort();
    };
  });

  const ruleText = $derived.by(() => {
    if (!draft || !settings) return '';
    const r = draft.decision_rule;
    const s = settings.decision_rule;
    if (r.consecutive_points === s.consecutive_points && r.min_probes_for_trend === s.min_probes_for_trend && r.slope_tolerance === s.slope_tolerance) return settings.rule_text;
    return `If the last ${r.consecutive_points} probes are all below the aim line, intensify; if all above, raise the goal or consider exit; otherwise, with at least ${r.min_probes_for_trend} probes, compare the trend slope to the aim slope (±${r.slope_tolerance} CS per week).`;
  });

  // ---------- save / discard ----------
  async function save() {
    if (!editable || !draft || !settings || saving) return;
    if (!valid) {
      saveError = 'Fix the highlighted fields, then save again.';
      tab = tabErrors.windows ? 'windows' : tabErrors.cuts ? 'cuts' : 'rule';
      return;
    }
    saving = true;
    saveError = null;
    serverErrors = {};
    try {
      const res = await unwrap(api.PUT('/api/v1/settings', { body: { version: settings.version, ...$state.snapshot(draft) } }));
      settings = res;
      draft = toDraft(res);
      toast('Settings saved. Tiers are recalculated.');
    } catch (e) {
      if (e instanceof ApiError && e.slug === 'stale-settings') {
        stale = true;
      } else if (e instanceof ApiError && e.status === 422) {
        serverErrors = e.fieldErrors;
        saveError = 'Could not save settings. Nothing was changed.';
      } else if (!(e instanceof ApiError && e.status === 401)) {
        saveError = 'Could not save settings. Nothing was changed.';
      }
    } finally {
      saving = false;
    }
  }
  function discard() {
    if (settings) draft = toDraft(settings);
    confirmDiscard = false;
    saveError = null;
    serverErrors = {};
  }
  function restoreDefaults() {
    if (!draft || !settings) return;
    const d = settings.defaults;
    draft.tier_cuts = draft.tier_cuts.map((c) => ({ ...c, ...d.tier_cut }));
    draft.decision_rule = { ...d.decision_rule };
  }
  function onkeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
      e.preventDefault();
      void save();
      return;
    }
    if (e.key === 'Escape' && dirty && editable && !dialogOpen()) {
      e.preventDefault();
      confirmDiscard = true;
    }
  }

  // tabs
  const TABS = [
    { id: 'windows', label: 'Windows' },
    { id: 'cuts', label: 'Tier cuts' },
    { id: 'rule', label: 'Decision rule' },
  ] as const;
  function onTabKey(e: KeyboardEvent) {
    const i = TABS.findIndex((t) => t.id === tab);
    let n = -1;
    if (e.key === 'ArrowRight') n = (i + 1) % TABS.length;
    else if (e.key === 'ArrowLeft') n = (i + TABS.length - 1) % TABS.length;
    else if (e.key === 'Home') n = 0;
    else if (e.key === 'End') n = TABS.length - 1;
    if (n >= 0) {
      e.preventDefault();
      const next = TABS[n];
      if (next) {
        tab = next.id;
        queueMicrotask(() => document.getElementById(`tab-${next.id}`)?.focus());
      }
    }
  }
  const cutInput = 'field h-8 w-16 rounded-sm border bg-surface px-2 text-right text-sm num';
</script>

<svelte:window {onkeydown} />

<header class="mb-6 flex flex-wrap items-end justify-between gap-4">
  <div>
    <h1 class="font-display text-2xl font-extrabold">Settings</h1>
    <p class="text-sm text-muted">Screening windows, tier cut scores and the progress-monitoring rule. Every recommendation names the rule it used.</p>
  </div>
  {#if editable}<Button variant="ghost" onclick={restoreDefaults}>Restore defaults</Button>{/if}
</header>

{#if loadError}
  <Banner message="Could not load settings. Try again." onretry={load} />
{:else if loading || !draft || !settings}
  <div class="card flex flex-col gap-4 p-6" aria-busy="true">
    {#each Array(5) as _, i (i)}<div class="flex gap-4"><Skeleton class="h-9 w-48" /><Skeleton class="h-9 w-40" /><Skeleton class="h-9 w-40" /></div>{/each}
  </div>
{:else}
  {#if !editable}<p class="mb-4 rounded-md bg-bg-sunk px-4 py-3 text-sm" role="note">Only admins can change these.</p>{/if}
  {#if stale}
    <div class="mb-4"><Banner message="Someone else saved settings since you opened this page. Nothing was changed. Reload to see their version."><Button size="sm" onclick={load}>Reload</Button></Banner></div>
  {:else if saveError}
    <div class="mb-4"><Banner message={saveError} /></div>
  {/if}

  <div role="tablist" aria-label="Settings sections" class="mb-4 flex gap-1 border-b border-border">
    {#each TABS as t (t.id)}
      {@const on = tab === t.id}
      <button
        type="button"
        role="tab"
        id="tab-{t.id}"
        aria-selected={on}
        aria-controls="panel-{t.id}"
        tabindex={on ? 0 : -1}
        class="-mb-px flex h-10 items-center gap-2 border-b-3 px-4 text-sm font-semibold {on ? 'border-accent text-text' : 'border-transparent text-muted hover:text-text'}"
        onclick={() => (tab = t.id)}
        onkeydown={onTabKey}
      >
        {t.label}
        {#if tabErrors[t.id]}<span class="size-2 rounded-pill bg-danger" aria-label="has errors"></span>{/if}
      </button>
    {/each}
  </div>

  <div class="pb-24">
    {#if tab === 'windows'}
      <div id="panel-windows" role="tabpanel" aria-labelledby="tab-windows" class="card p-6">
        <p class="mb-4 text-sm text-muted">Three screening windows per school year. They cannot overlap. A window is open between its start and end dates (inclusive).</p>
        <div class="flex flex-col gap-4">
          {#each draft.windows as w, i (w.id)}
            {@const st = settings.windows.find((x) => x.id === w.id)}
            <fieldset class="grid items-start gap-3 border-b border-border pb-4 last:border-b-0 sm:grid-cols-[1fr_1fr_1fr_auto]">
              <legend class="sr-only">{w.name || `Window ${i + 1}`}</legend>
              <Input label="Name" bind:value={w.name} readonly={!editable} maxlength={40} error={serverErr(`windows[${i}].name`)} />
              <Input label="Start" type="date" bind:value={w.start_date} readonly={!editable} error={serverErr(`windows[${i}].start_date`)} />
              <Input label="End" type="date" bind:value={w.end_date} readonly={!editable} error={serverErr(`windows[${i}].end_date`)} />
              <div class="flex h-full items-end pb-2">
                {#if st}<span class="rounded-pill px-2.5 py-0.5 text-xs font-semibold {st.status === 'open' ? 'bg-accent-soft text-accent' : 'bg-bg-sunk text-muted'}">{st.status === 'open' ? 'Open' : st.status === 'closed' ? 'Closed' : 'Upcoming'}</span>{/if}
              </div>
              {#if windowErrors[i]}<p class="text-sm text-danger sm:col-span-4" role="alert">{windowErrors[i]}</p>{/if}
            </fieldset>
          {:else}
            <p class="text-sm text-muted">No windows are set for this school year.</p>
          {/each}
        </div>
      </div>
    {:else if tab === 'cuts'}
      <div id="panel-cuts" role="tabpanel" aria-labelledby="tab-cuts" class="grid gap-6 xl:grid-cols-[1fr_20rem]">
        <section class="card overflow-x-auto p-6" aria-labelledby="cuts-h">
          <h2 id="cuts-h" class="mb-1 font-display text-lg font-extrabold">Percentile cut scores</h2>
          <p class="mb-4 text-sm text-muted">Local percentile at or above each cut. Below Support is Intensive. Tiers are computed when read, so saving re-tiers existing results.</p>
          <table class="w-full text-sm">
            <thead class="text-muted">
              <tr class="h-9 border-b border-border">
                <th scope="col" class="text-left font-semibold">Grade</th>
                <th scope="col" class="text-left font-semibold">Window</th>
                <th scope="col" class="px-2 text-right font-semibold"><span class="inline-flex items-center gap-1"><TierGlyph tier="on_track" class="text-tier-ontrack text-xs" />On Track ≥</span></th>
                <th scope="col" class="px-2 text-right font-semibold"><span class="inline-flex items-center gap-1"><TierGlyph tier="watch" class="text-tier-watch text-xs" />Watch ≥</span></th>
                <th scope="col" class="px-2 text-right font-semibold"><span class="inline-flex items-center gap-1"><TierGlyph tier="support" class="text-tier-support text-xs" />Support ≥</span></th>
                <th scope="col" class="px-2 text-left font-semibold"><span class="inline-flex items-center gap-1"><TierGlyph tier="intensive" class="text-tier-intensive text-xs" />Intensive</span></th>
              </tr>
            </thead>
            <tbody>
              {#each draft.tier_cuts as c, i (`${c.grade}-${c.season}`)}
                {@const label = `${gradeName(c.grade)} ${SEASON_LABEL[c.season]}`}
                {@const err = cutErrors[i] ?? serverErr(`tier_cuts[${i}].on_track_min`) ?? serverErr(`tier_cuts[${i}].watch_min`) ?? serverErr(`tier_cuts[${i}].support_min`)}
                <tr class="border-b border-border {i > 0 && draft.tier_cuts[i - 1]?.grade !== c.grade ? 'border-t-2 border-t-border' : ''}">
                  <td class="py-1.5 font-semibold">{i === 0 || draft.tier_cuts[i - 1]?.grade !== c.grade ? gradeName(c.grade) : ''}</td>
                  <td class="py-1.5">{SEASON_LABEL[c.season]}</td>
                  <td class="px-2 py-1.5 text-right"><input type="number" min="2" max="99" class="{cutInput} {err ? 'border-danger' : 'border-border-strong'}" bind:value={c.on_track_min} readonly={!editable} aria-label="{label}: On Track minimum percentile" aria-invalid={err ? 'true' : undefined} aria-describedby={err ? `cut-err-${i}` : undefined} /></td>
                  <td class="px-2 py-1.5 text-right"><input type="number" min="1" max="98" class="{cutInput} {err ? 'border-danger' : 'border-border-strong'}" bind:value={c.watch_min} readonly={!editable} aria-label="{label}: Watch minimum percentile" aria-invalid={err ? 'true' : undefined} aria-describedby={err ? `cut-err-${i}` : undefined} /></td>
                  <td class="px-2 py-1.5 text-right"><input type="number" min="1" max="97" class="{cutInput} {err ? 'border-danger' : 'border-border-strong'}" bind:value={c.support_min} readonly={!editable} aria-label="{label}: Support minimum percentile" aria-invalid={err ? 'true' : undefined} aria-describedby={err ? `cut-err-${i}` : undefined} /></td>
                  <td class="px-2 py-1.5 text-muted num">below {c.support_min}</td>
                </tr>
                {#if err}<tr><td colspan="6" class="pb-2"><p id="cut-err-{i}" class="text-sm text-danger" role="alert">{err}</p></td></tr>{/if}
              {/each}
            </tbody>
          </table>
        </section>
        <section class="card h-fit p-5" aria-labelledby="prev-h">
          <h2 id="prev-h" class="eyebrow">Live preview</h2>
          <div aria-live="polite" class="mt-2 text-sm" data-testid="cut-preview">
            {#if !editable}
              <p class="text-muted">Only admins can preview cut changes.</p>
            {:else if changedCuts.length === 0}
              <p class="text-muted">Change a cut score to see how many students would move tier.</p>
            {:else if cutErrors.some(Boolean)}
              <p class="text-muted">{ORDER_MSG}</p>
            {:else if previewState === 'loading'}
              <p class="text-muted">Calculating…</p>
            {:else if previewState === 'error'}
              <p class="text-danger">Could not calculate the preview.</p>
            {:else if preview}
              <p class="font-display text-lg font-extrabold">If saved: {plural(preview.moved, 'student')} move tier ({preview.up} up, {preview.down} down)</p>
              <p class="text-xs text-muted">Out of {preview.total} screening results this school year.</p>
              {#if preview.matrix.length > 0}
                <table class="mt-3 w-full text-sm">
                  <caption class="sr-only">Moves by tier</caption>
                  <thead class="text-muted"><tr class="border-b border-border"><th scope="col" class="text-left font-semibold">From</th><th scope="col" class="text-left font-semibold">To</th><th scope="col" class="text-right font-semibold">Students</th></tr></thead>
                  <tbody>
                    {#each preview.matrix as m (`${m.from}-${m.to}`)}
                      <tr class="h-8 border-b border-border last:border-b-0">
                        <td><span class="inline-flex items-center gap-1"><TierGlyph tier={m.from} class="text-xs" />{TIER_LABEL[m.from]}</span></td>
                        <td><span class="inline-flex items-center gap-1">→ <TierGlyph tier={m.to} class="text-xs" />{TIER_LABEL[m.to]}</span></td>
                        <td class="text-right num">{m.count}</td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              {/if}
            {/if}
          </div>
        </section>
      </div>
    {:else}
      <div id="panel-rule" role="tabpanel" aria-labelledby="tab-rule" class="card flex flex-col gap-5 p-6">
        <div class="grid gap-4 sm:grid-cols-3">
          <Input label="Consecutive points" type="number" min="3" max="6" bind:value={draft.decision_rule.consecutive_points} readonly={!editable} help="Points in a row above or below the aim line." error={ruleErrors.k ?? serverErr('decision_rule.consecutive_points')} />
          <Input label="Minimum probes for trend" type="number" min="4" max="12" bind:value={draft.decision_rule.min_probes_for_trend} readonly={!editable} help="Before this, the trend is provisional." error={ruleErrors.m ?? serverErr('decision_rule.min_probes_for_trend')} />
          <Input label="Slope comparison tolerance" type="number" min="0" max="5" step="0.1" bind:value={draft.decision_rule.slope_tolerance} readonly={!editable} help="CS per week either side of the aim slope." error={ruleErrors.tol ?? serverErr('decision_rule.slope_tolerance')} />
        </div>
        <div class="rounded-md bg-surface-2 p-4">
          <h2 class="eyebrow mb-1">The rule, as teachers will read it</h2>
          <p aria-live="polite">{ruleText}</p>
        </div>
      </div>
    {/if}
  </div>

  {#if dirty && editable}
    <div class="sticky bottom-0 z-20 -mx-6 flex items-center gap-3 border-t border-border bg-surface px-6 py-3 shadow-md" role="region" aria-label="Save changes">
      <span class="text-sm font-semibold">Unsaved changes</span>
      <span class="text-xs text-muted">Last saved settings: version {settings.version}{settings.windows[0] ? ` · ${fmtDate(settings.windows[0].start_date)} start` : ''}</span>
      <div class="ml-auto flex gap-2">
        <Button variant="ghost" onclick={() => (confirmDiscard = true)}>Discard</Button>
        <Button variant="primary" kbd="⌘S" loading={saving} onclick={save}>Save</Button>
      </div>
    </div>
  {/if}
{/if}

{#if confirmDiscard}
  <ConfirmModal title="Discard changes" message="Discard your unsaved changes? The saved settings stay as they are." confirmLabel="Discard changes" onconfirm={discard} oncancel={() => (confirmDiscard = false)} />
{/if}
