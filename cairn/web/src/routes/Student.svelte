<script lang="ts">
  import { api, ApiError, unwrap } from '../lib/api/client';
  import type { Decision, StudentDetail } from '../lib/api/types';
  import GrowthChart from '../lib/charts/GrowthChart.svelte';
  import Banner from '../lib/components/Banner.svelte';
  import Button from '../lib/components/Button.svelte';
  import ConfirmModal from '../lib/components/ConfirmModal.svelte';
  import Input from '../lib/components/Input.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import TierChip from '../lib/components/TierChip.svelte';
  import { fmtDate, fmtDateLong, fmtSigned, gradeName, ordinal, parseDate, STOP_LABEL, todayISO } from '../lib/format';
  import { navigate } from '../lib/router.svelte';
  import { dialogOpen, hasModifier, isTyping } from '../lib/shortcuts';
  import { toast } from '../lib/toast.svelte';

  let { studentId }: { studentId: string } = $props();

  let d = $state<StudentDetail | null>(null);
  let loading = $state(true);
  let error = $state(false);

  async function load(quiet = false) {
    if (!quiet) loading = true;
    error = false;
    try {
      d = await unwrap(api.GET('/api/v1/students/{studentId}', { params: { path: { studentId } } }));
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 401)) error = true;
    } finally {
      loading = false;
    }
  }
  $effect(() => {
    void load();
  });
  $effect(() => {
    document.title = `${d ? `${d.student.first_name} ${d.student.last_name}` : 'Student'} · Cairn`;
  });

  const openWindow = $derived(d?.windows.find((w) => w.status === 'open') ?? null);
  const history = $derived(d ? [...d.tests].sort((a, b) => b.date.localeCompare(a.date)) : []);
  const activeIv = $derived(d?.interventions.find((i) => i.end_date === null) ?? null);
  const pastIvs = $derived(d?.interventions.filter((i) => i.end_date !== null) ?? []);

  function startTest(kind: 'screening' | 'probe') {
    if (kind === 'screening' && !openWindow) return;
    navigate(`/test/new?student=${studentId}&kind=${kind}`);
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || isTyping(e) || hasModifier(e) || dialogOpen() || !d) return;
    if (e.key === 'n') {
      e.preventDefault();
      startTest('screening');
    } else if (e.key === 'p') {
      e.preventDefault();
      startTest('probe');
    }
  }

  // ---------- decision ----------
  const VERDICT: Record<Decision['verdict'], { label: string; cls: string }> = {
    keep_going: { label: 'Keep going', cls: 'bg-accent-soft text-accent' },
    intensify: { label: 'Intensify', cls: 'bg-tier-support-bg text-tier-support-fg' },
    raise_goal: { label: 'Raise goal or consider exit', cls: 'bg-tier-ontrack-bg text-tier-ontrack-fg' },
    insufficient_data: { label: 'Not enough data yet', cls: 'bg-bg-sunk text-text' },
    no_goal: { label: 'Set a goal first', cls: 'bg-bg-sunk text-text' },
  };
  const POS = { above: '↑ Above', below: '↓ Below', on: '= On' } as const;

  // ---------- goal editor ----------
  let target = $state<number | null>(null);
  let endDate = $state('');
  let rebaseline = $state(false);
  let goalBusy = $state(false);
  let goalErr = $state<{ target?: string; end?: string; form?: string }>({});
  $effect(() => {
    if (d) {
      target = d.goal?.target_cs ?? null;
      endDate = d.goal?.end_date ?? '';
      rebaseline = false;
    }
  });
  const baseline = $derived(
    d ? (d.goal && !rebaseline ? { date: d.goal.baseline_date, cs: d.goal.baseline_cs } : d.goal_baseline) : null,
  );
  /** Display-only preview; the saved goal's aim slope comes from the API. */
  const implied = $derived.by(() => {
    if (!baseline || !target || !endDate) return null;
    const weeks = (parseDate(endDate).getTime() - parseDate(baseline.date).getTime()) / (7 * 86_400_000);
    if (weeks <= 0) return null;
    return (target - baseline.cs) / weeks;
  });
  async function saveGoal(e: SubmitEvent) {
    e.preventDefault();
    goalErr = {};
    if (!target || target < 100 || target > 900) goalErr.target = 'Enter a target between 100 and 900.';
    if (!endDate) goalErr.end = 'Choose an end date.';
    if (goalErr.target || goalErr.end) return;
    goalBusy = true;
    try {
      await unwrap(api.PUT('/api/v1/students/{studentId}/goal', { params: { path: { studentId } }, body: { target_cs: target as number, end_date: endDate, rebaseline } }));
      toast('Goal saved.');
      await load(true);
    } catch (err) {
      if (err instanceof ApiError) {
        const fe = err.fieldErrors;
        goalErr = {
          target: fe['target_cs']?.[0],
          end: fe['end_date']?.[0],
          form: !fe['target_cs'] && !fe['end_date'] ? (err.problem?.detail ?? 'Could not save the goal. Try again.') : undefined,
        };
      }
    } finally {
      goalBusy = false;
    }
  }

  // ---------- interventions ----------
  let startOpen = $state(false);
  let stopOpen = $state(false);
  let ivName = $state('');
  let ivDate = $state(todayISO());
  let ivBusy = $state(false);
  let ivErr = $state<string | null>(null);
  async function startIntervention() {
    ivErr = null;
    if (!ivName.trim()) {
      ivErr = 'Name the intervention.';
      return;
    }
    ivBusy = true;
    try {
      await unwrap(api.POST('/api/v1/students/{studentId}/interventions', { params: { path: { studentId } }, body: { name: ivName.trim(), start_date: ivDate } }));
      startOpen = false;
      toast('Intervention started.');
      await load(true);
    } catch (err) {
      ivErr = err instanceof ApiError ? (err.fieldErrors['start_date']?.[0] ?? err.fieldErrors['name']?.[0] ?? err.problem?.detail ?? 'Could not start the intervention.') : 'Could not start the intervention.';
    } finally {
      ivBusy = false;
    }
  }
  async function stopIntervention() {
    if (!activeIv) return;
    ivBusy = true;
    try {
      await unwrap(api.POST('/api/v1/interventions/{interventionId}/end', { params: { path: { interventionId: activeIv.id } }, body: { end_date: todayISO() } }));
      stopOpen = false;
      toast('Intervention stopped.');
      await load(true);
    } catch (err) {
      stopOpen = false;
      toast(err instanceof ApiError && err.problem?.detail ? err.problem.detail : 'Could not stop the intervention.', { kind: 'error' });
    } finally {
      ivBusy = false;
    }
  }
</script>

<svelte:window {onkeydown} />

{#if error}
  <h1 class="mb-4 font-display text-2xl font-extrabold">Student</h1>
  <Banner message="Could not load {d ? `${d.student.first_name}'s` : "this student's"} data. Try again." onretry={() => load()} />
{:else if loading || !d}
  <div aria-busy="true" class="flex flex-col gap-6">
    <h1 class="sr-only">Loading student</h1>
    <div class="flex items-center gap-4"><Skeleton class="h-8 w-64" /><Skeleton class="h-6 w-24 rounded-pill" /></div>
    <div class="grid gap-6 lg:grid-cols-12">
      <div class="card p-5 lg:col-span-8"><Skeleton class="h-80 w-full" /></div>
      <div class="flex flex-col gap-6 lg:col-span-4"><div class="card p-5"><Skeleton class="h-32 w-full" /></div><div class="card p-5"><Skeleton class="h-32 w-full" /></div></div>
    </div>
  </div>
{:else}
  {@const s = d.student}
  <header class="mb-6 flex flex-wrap items-start justify-between gap-4">
    <div class="min-w-0">
      <p class="text-sm text-muted"><a class="link" href="/classes/{s.class_id}">{s.class_name}</a> · {s.school_name}</p>
      <div class="mt-1 flex flex-wrap items-center gap-3">
        <h1 class="font-display text-2xl font-extrabold">{s.first_name} {s.last_name}</h1>
        <TierChip tier={d.current?.tier ?? null} />
      </div>
      <p class="mt-1 text-sm text-muted">
        {gradeName(s.grade)}
        {#if d.current}· <span class="font-semibold text-text num">CS {d.current.cs}</span> <span class="num">± {d.current.cs_se}</span> · {ordinal(d.current.percentile)} percentile · tested {fmtDate(d.current.tested_at)}{/if}
      </p>
    </div>
    <div class="flex flex-wrap items-center gap-2">
      <Button kbd="N" disabled={!openWindow} title={openWindow ? `Start a ${openWindow.name} screening` : 'No screening window is open.'} onclick={() => startTest('screening')}>Start screening</Button>
      <Button variant="primary" kbd="P" onclick={() => startTest('probe')}>Start probe</Button>
    </div>
  </header>

  <div class="grid gap-6 lg:grid-cols-12">
    <div class="flex min-w-0 flex-col gap-6 lg:col-span-8">
      <section class="card p-5" aria-labelledby="growth-h">
        <h2 id="growth-h" class="mb-3 font-display text-lg font-extrabold">Growth</h2>
        {#if d.tests.length === 0}<p class="mb-2 text-sm text-muted">No tests yet. Start a screening to place this student on the Cairn Scale.</p>{/if}
        <GrowthChart detail={d} probesNeeded={d.decision.probes_needed} />
      </section>

      <section class="card overflow-hidden" aria-labelledby="hist-h">
        <h2 id="hist-h" class="px-5 pt-5 pb-3 font-display text-lg font-extrabold">Test history</h2>
        {#if history.length === 0}
          <p class="px-5 pb-5 text-sm text-muted">No tests yet. Start a screening to place this student on the Cairn Scale.</p>
        {:else}
          <div class="overflow-x-auto">
            <table class="w-full text-sm">
              <thead class="text-muted">
                <tr class="h-9 border-y border-border">
                  <th scope="col" class="px-5 text-left font-semibold">Date</th>
                  <th scope="col" class="px-3 text-left font-semibold">Type</th>
                  <th scope="col" class="px-3 text-right font-semibold">CS ± SE</th>
                  <th scope="col" class="px-3 text-right font-semibold">Items</th>
                  <th scope="col" class="px-3 text-left font-semibold">Stopped</th>
                  <th scope="col" class="px-5 text-right font-semibold"><span class="sr-only">Trace</span></th>
                </tr>
              </thead>
              <tbody>
                {#each history as tr (tr.session_id)}
                  <tr class="h-11 border-b border-border last:border-b-0">
                    <td class="px-5 num">{fmtDateLong(tr.date)}</td>
                    <td class="px-3">
                      {tr.kind === 'screening' ? 'Screening' : 'Probe'}
                      {#if !tr.counted}<span class="ml-1 rounded-pill bg-bg-sunk px-2 py-0.5 text-xs text-muted">Simulated</span>{/if}
                    </td>
                    <td class="px-3 text-right num">{tr.cs} <span class="text-muted">± {tr.cs_se}</span></td>
                    <td class="px-3 text-right num">{tr.items}</td>
                    <td class="px-3"><span class="rounded-pill border border-border px-2 py-0.5 text-xs whitespace-nowrap">{STOP_LABEL[tr.stop_reason]}</span></td>
                    <td class="px-5 text-right"><a class="link" href="/results/{tr.session_id}">Replay trace</a></td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {/if}
      </section>
    </div>

    <div class="flex flex-col gap-6 lg:col-span-4">
      <section class="card p-5" aria-labelledby="dec-h">
        <h2 id="dec-h" class="eyebrow">Decision rule</h2>
        <p role="status" class="mt-2 inline-flex rounded-md px-3 py-1.5 font-display text-xl font-extrabold {VERDICT[d.decision.verdict].cls}">{VERDICT[d.decision.verdict].label}</p>
        <p class="mt-3 text-sm">{d.decision.explanation}</p>
        {#if d.decision.verdict === 'insufficient_data'}
          <div class="mt-3 flex items-center gap-1.5" role="img" aria-label="{d.decision.probes_count} of {d.decision.probes_needed} probes">
            {#each Array(d.decision.probes_needed) as _, i (i)}
              <span class="size-3 rounded-pill {i < d.decision.probes_count ? 'bg-chart-probe' : 'border border-border-strong'}"></span>
            {/each}
          </div>
        {/if}
        {#if d.decision.last_points.length > 0}
          <table class="mt-4 w-full text-sm">
            <caption class="sr-only">Last points versus the aim line</caption>
            <thead class="text-muted"><tr class="h-8 border-b border-border"><th scope="col" class="text-left font-semibold">Date</th><th scope="col" class="text-right font-semibold">CS</th><th scope="col" class="text-right font-semibold">Aim</th><th scope="col" class="pl-3 text-left font-semibold">vs aim</th></tr></thead>
            <tbody>
              {#each d.decision.last_points as p (p.date + p.cs)}
                <tr class="h-8 border-b border-border last:border-b-0"><td>{fmtDate(p.date)}</td><td class="text-right num">{p.cs}</td><td class="text-right num">{p.aim_cs.toFixed(1)}</td><td class="pl-3">{POS[p.position]}</td></tr>
              {/each}
            </tbody>
          </table>
        {/if}
        {#if d.decision.aim_slope !== null}
          <dl class="mt-4 grid grid-cols-2 gap-2 text-sm">
            <div class="rounded-md bg-surface-2 p-2"><dt class="text-xs text-muted">Trend slope</dt><dd class="font-mono num">{d.decision.trend_slope !== null ? `${fmtSigned(d.decision.trend_slope)} CS/wk` : '–'}</dd></div>
            <div class="rounded-md bg-surface-2 p-2"><dt class="text-xs text-muted">Aim slope (± {d.decision.slope_tolerance})</dt><dd class="font-mono num">{fmtSigned(d.decision.aim_slope)} CS/wk</dd></div>
          </dl>
        {/if}
      </section>

      <section class="card p-5" aria-labelledby="goal-h">
        <h2 id="goal-h" class="eyebrow">Goal</h2>
        {#if !d.goal && !d.goal_baseline}
          <p class="mt-2 text-sm text-muted">Set a goal after the first test. The goal starts from the latest score.</p>
        {:else}
          <form class="mt-3 flex flex-col gap-3" onsubmit={saveGoal} novalidate>
            {#if baseline}<p class="text-sm text-muted">Baseline <span class="font-semibold text-text num">{baseline.cs}</span> on {fmtDate(baseline.date)}</p>{/if}
            <div class="grid grid-cols-2 gap-3">
              <Input label="Target CS" type="number" min="100" max="900" bind:value={target} error={goalErr.target} />
              <Input label="End date" type="date" bind:value={endDate} error={goalErr.end} />
            </div>
            {#if d.goal}
              <label class="flex items-center gap-2 text-sm"><input type="checkbox" bind:checked={rebaseline} class="size-4 accent-accent" />Start from the latest score (new baseline)</label>
            {/if}
            <p class="text-sm" aria-live="polite">
              {#if implied !== null}<span class="font-semibold num">{fmtSigned(implied)} CS per week</span> <span class="text-muted">needed</span>{:else}&nbsp;{/if}
            </p>
            {#if goalErr.form}<p class="text-sm text-danger" role="alert">{goalErr.form}</p>{/if}
            <div><Button type="submit" variant="primary" loading={goalBusy}>Save goal</Button></div>
          </form>
        {/if}
      </section>

      <section class="card p-5" aria-labelledby="iv-h">
        <h2 id="iv-h" class="eyebrow">Intervention</h2>
        {#if activeIv}
          <p class="mt-2 font-semibold">{activeIv.name}, since {fmtDate(activeIv.start_date)}</p>
          <div class="mt-3"><Button variant="danger" onclick={() => (stopOpen = true)}>Stop intervention</Button></div>
        {:else}
          <p class="mt-2 text-sm text-muted">No active intervention.</p>
          <div class="mt-3"><Button onclick={() => { ivName = ''; ivDate = todayISO(); ivErr = null; startOpen = true; }}>Start intervention</Button></div>
        {/if}
        {#if pastIvs.length > 0}
          <ul class="mt-4 flex flex-col gap-1 border-t border-border pt-3 text-sm text-muted">
            {#each pastIvs as iv (iv.id)}<li>{iv.name}: {fmtDate(iv.start_date)} – {fmtDate(iv.end_date)}</li>{/each}
          </ul>
        {/if}
      </section>
    </div>
  </div>

  {#if startOpen}
    <Modal title="Start intervention" onclose={() => (startOpen = false)}>
      <form id="iv-form" class="flex flex-col gap-4" onsubmit={(e) => { e.preventDefault(); void startIntervention(); }} novalidate>
        <Input label="Name" bind:value={ivName} maxlength={80} placeholder="Number Talks" data-autofocus error={ivErr} />
        <Input label="Start date" type="date" bind:value={ivDate} />
      </form>
      {#snippet footer()}
        <Button variant="ghost" onclick={() => (startOpen = false)}>Cancel</Button>
        <Button variant="primary" type="submit" form="iv-form" loading={ivBusy}>Start intervention</Button>
      {/snippet}
    </Modal>
  {/if}
  {#if stopOpen && activeIv}
    <ConfirmModal title="Stop intervention" message="Stop {activeIv.name} as of today? The phase stays on the growth chart." confirmLabel="Stop intervention" danger busy={ivBusy} onconfirm={stopIntervention} oncancel={() => (stopOpen = false)} />
  {/if}
{/if}
