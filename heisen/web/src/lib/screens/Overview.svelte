<script lang="ts">
  import { untrack } from 'svelte';
  import { api, unwrap, type S } from '../api/client';
  import { session } from '../state/session.svelte';
  import { router } from '../state/router.svelte';
  import { onKeys } from '../state/keys.svelte';
  import { PolicySim, WINDOWS, asWin, type Win } from '../state/policy.svelte';
  import { num, pct, minutes, hoursApprox, relative, plural } from '../format';
  import KpiTile from '../ui/KpiTile.svelte';
  import Segmented from '../ui/Segmented.svelte';
  import StateBlock from '../ui/StateBlock.svelte';
  import Button from '../ui/Button.svelte';
  import FlakeMatrix from './FlakeMatrix.svelte';
  import PolicySimulator from './PolicySimulator.svelte';
  import ApplyPolicyModal from './ApplyPolicyModal.svelte';

  const q = router.query;
  let win = $state<Win>(asWin(q.get('w'), 30));
  let overview = $state<S['Overview'] | null>(null);
  let matrix = $state<S['Matrix'] | null>(null);
  let project = $state<S['Project'] | null>(null);
  let loading = $state(true);
  let error = $state<unknown>(null);
  let highlight = $state<number | null>(null);
  let applyOpen = $state(false);

  const sim = new PolicySim(() => session.slug);
  const qFlip = q.get('flip');
  const qPairs = q.get('pairs');
  const qWin = q.get('win');
  void sim.init({
    flip: qFlip ? Number(qFlip) : undefined,
    pairs: qPairs ? Number(qPairs) : undefined,
    win: qWin ? asWin(qWin) : undefined,
  });

  let seq = 0;
  async function load() {
    const my = ++seq;
    loading = true;
    error = null;
    const p = { path: { p: session.slug }, query: { window: win } };
    try {
      const [o, m, pr] = await Promise.all([
        unwrap(api.GET('/api/v1/projects/{p}/overview', { params: p })),
        unwrap(
          api.GET('/api/v1/projects/{p}/matrix', {
            params: { ...p, query: { ...p.query, runs: 40, limit: 500 } },
          }),
        ),
        project
          ? Promise.resolve(project)
          : unwrap(api.GET('/api/v1/projects/{p}', { params: { path: p.path } })),
      ]);
      if (my !== seq) return;
      overview = o;
      matrix = m;
      project = pr;
    } catch (e) {
      if (my === seq) error = e;
    } finally {
      if (my === seq) loading = false;
    }
  }

  $effect(() => {
    void win;
    untrack(() => {
      router.setQuery({ w: win === 30 ? null : win });
      void load();
    });
  });

  // Live re-score: any slider/window change -> debounced preview.
  $effect(() => {
    if (!sim.ready) return;
    const d = sim.draft;
    untrack(() => {
      router.setQuery({
        flip: Math.round(d.min_flip_rate * 100),
        pairs: d.min_evidence_pairs,
        win: d.window_days,
      });
      sim.schedule();
    });
  });
  $effect(() => () => sim.dispose());

  $effect(() =>
    onKeys((e) => {
      if (e.key !== '[' && e.key !== ']') return;
      const i = WINDOWS.indexOf(win) + (e.key === ']' ? 1 : -1);
      if (i >= 0 && i < WINDOWS.length) win = WINDOWS[i];
      return true;
    }),
  );

  const changes = $derived(new Map((sim.result?.changes ?? []).map((c) => [c.test_id, c])));
  const empty = $derived(overview != null && (overview.runs === 0 || overview.computed_at == null));
  const allHealthy = $derived(
    overview != null && overview.kpis.flaky_tests.value === 0 && overview.kpis.broken_tests.value === 0,
  );
  const k = $derived(overview?.kpis);

  function delta(kpi: S['Kpi'] | undefined): { text: string; sign: number } | null {
    if (!kpi || kpi.previous == null) return null;
    const d = kpi.value - kpi.previous;
    return { text: `${d > 0 ? '+' : d < 0 ? '−' : '±'}${num(Math.abs(d))}`, sign: d };
  }
  function pick(id: number) {
    highlight = highlight === id ? null : id;
  }
</script>

<div class="page">
  <header class="page-h">
    <div class="min-w-0">
      <h1>Overview</h1>
      <p class="sub mt-0.5 sm:truncate">
        {session.project?.name ?? session.slug}
        {#if overview}· {plural(overview.runs, 'run')} · {plural(overview.evidence_pairs, 'evidence pair')} · updated
          {relative(overview.computed_at)}{/if}
      </p>
    </div>
    <Segmented
      label="Analysis window"
      options={WINDOWS.map((w) => ({ value: w, label: `${w}d` }))}
      value={win}
      onchange={(v) => (win = v)}
    />
  </header>

  {#if error && !overview}
    <div class="card">
      <StateBlock
        title="Couldn't load the overview."
        body="The API didn't answer. Check that the Heisen server is running, then retry."
        {error}
        onretry={load}
      />
    </div>
  {:else if empty}
    <div class="card">
      <StateBlock
        title="Nothing to analyze yet"
        body="Heisen needs a few CI runs to find flaky tests. Upload JUnit XML from CI and this page fills in."
      >
        {#snippet actions()}<a class="btn btn-primary" href="/runs">Set up ingest</a>{/snippet}
      </StateBlock>
    </div>
  {:else}
    <section class="kpis" aria-label="Key numbers, last {win} days">
      {#snippet fl()}
        {@const d = delta(k?.flaky_tests)}
        {#if d}<b style="color:var(--s-flaky)">{d.text}</b> vs previous {win}d{/if}{#if project?.tests_count}<span
            class="px-1"
          >
            ·
          </span>{pct((k?.flaky_tests.value ?? 0) / project.tests_count, 1)} of suite{/if}
      {/snippet}
      {#snippet br()}
        {@const d = delta(k?.broken_tests)}
        {#if k?.broken_tests.value === 0}nothing red since a commit{:else if d}<b
            style="color:var(--s-broken)"
          >
            {d.text}
          </b>
          vs previous {win}d · red, not flaky{:else}red, not flaky{/if}
      {/snippet}
      {#snippet rr()}attempts spent on passing-on-retry tests{/snippet}
      {#snippet ci()}
        {@const d = delta(k?.ci_ms_lost)}
        {hoursApprox(k?.ci_ms_lost.value ?? 0)}{#if d && k?.ci_ms_lost.previous}<span class="px-1">
            ·
          </span>{d.sign > 0 ? '+' : '−'}{num(Math.abs(minutes(k.ci_ms_lost.value - k.ci_ms_lost.previous)))} min
          vs previous{/if}
      {/snippet}
      <KpiTile
        label="Flaky tests"
        tone="flaky"
        loading={!overview}
        value={num(k?.flaky_tests.value)}
        series={k?.flaky_tests.series}
        delta={fl}
      />
      <KpiTile
        label="Broken tests"
        tone="broken"
        loading={!overview}
        value={num(k?.broken_tests.value)}
        series={k?.broken_tests.series}
        delta={br}
      />
      <KpiTile
        label="Re-runs caused"
        tone="fail"
        loading={!overview}
        value={num(k?.reruns_caused.value)}
        series={k?.reruns_caused.series}
        delta={rr}
      />
      <KpiTile
        label="CI minutes lost"
        tone="accent"
        loading={!overview}
        value={num(minutes(k?.ci_ms_lost.value ?? 0))}
        series={k?.ci_ms_lost.series}
        delta={ci}
      />
    </section>

    <div class="cols">
      <section class="card min-w-0" aria-labelledby="mx-h">
        <div class="card-h">
          <h2 id="mx-h">
            Flake matrix <span class="font-normal text-muted max-sm:hidden">
              · worst first · last {matrix?.runs.length ?? 40} runs
            </span>
          </h2>
          <ul class="legend" aria-label="Legend">
            <li><i class="hc hc-pass"></i>pass</li>
            <li><i class="hc hc-fail"></i>fail</li>
            <li><i class="hc hc-retry"></i>retry passed</li>
            <li><i class="hc hc-broken"></i>broken</li>
            <li><i class="hc hc-pass hc-q"></i>quarantined</li>
          </ul>
        </div>
        {#if !matrix}
          <div class="space-y-[9px] px-4 py-4" aria-busy="true" aria-label="Loading matrix">
            {#each Array(12) as _, i (i)}
              <div class="flex items-center gap-3">
                <div class="sk h-3 w-[220px]"></div>
                <div class="sk h-[15px] flex-1"></div>
              </div>
            {/each}
          </div>
        {:else if allHealthy || matrix.rows.length === 0}
          <StateBlock
            title="All healthy"
            body="No flaky tests in the last {win} days. {num(overview?.runs ?? 0)} runs, {num(
              overview?.evidence_pairs ?? 0,
            )} pass-and-fail pairs on the same commit."
          />
        {:else}
          <div class="pt-2">
            <FlakeMatrix {matrix} {changes} bind:highlight stale={loading} />
          </div>
        {/if}
      </section>

      <aside class="card sim" aria-label="Policy simulator">
        <div class="card-h">
          <h2>Policy simulator</h2>
          <span class="badge" style="background:var(--h-accent-soft);color:var(--h-accent)">
            draft, not enforced
          </span>
        </div>
        <PolicySimulator {sim} onpick={pick} {highlight}>
          {#snippet footer()}
            <Button variant="primary" disabled={!sim.result} onclick={() => (applyOpen = true)}>
              Apply policy
            </Button>
            <Button onclick={() => sim.reset()}>Reset</Button>
          {/snippet}
        </PolicySimulator>
      </aside>
    </div>

    {#if sim.result}
      <div class="sticky-sum" aria-hidden="true">
        <span><b class="mono">{sim.result.impact.would_quarantine}</b> would quarantine</span>
        <span style="color:var(--s-broken)">
          <b class="mono">{sim.result.impact.risk_hidden_failures}</b> risks
        </span>
      </div>
    {/if}
  {/if}
</div>

<ApplyPolicyModal
  open={applyOpen}
  {sim}
  onclose={() => (applyOpen = false)}
  ondone={() => {
    void load();
    void sim.run();
  }}
/>

<style>
  .kpis {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 12px;
    margin-bottom: 14px;
  }
  .cols {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 348px;
    gap: 14px;
    align-items: start;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    font-size: 12px;
    color: var(--s-muted);
  }
  .legend li {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }
  .legend i {
    width: 10px;
    height: 10px;
  }
  .sim {
    display: flex;
    flex-direction: column;
    align-self: stretch;
    contain: size;
    min-height: 640px;
  }
  .sticky-sum {
    display: none;
  }
  @media (max-width: 1199.98px) {
    .kpis {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .cols {
      grid-template-columns: minmax(0, 1fr);
    }
    .sim {
      contain: none;
      min-height: 0;
    }
  }
  @media (max-width: 639.98px) {
    .kpis {
      gap: 8px;
    }
    .legend {
      display: none;
    }
    .sticky-sum {
      display: flex;
      justify-content: space-between;
      position: fixed;
      left: 0;
      right: 0;
      bottom: calc(56px + env(safe-area-inset-bottom));
      z-index: 20;
      padding: 10px 16px;
      background: var(--h-surface);
      border-top: 1px solid var(--h-border);
      font-size: 13px;
    }
    .page {
      padding-bottom: calc(130px + env(safe-area-inset-bottom));
    }
  }
</style>
