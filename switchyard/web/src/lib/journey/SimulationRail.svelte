<script lang="ts">
  // Simulation rail: source toggle, totals, suppression reasons, holdout uplift with its CI, trace entry.
  import { onMount } from 'svelte';
  import type { Guardrails, SimulationResult } from '../api/types';
  import Button from '../components/Button.svelte';
  import ErrorState from '../components/ErrorState.svelte';
  import Input from '../components/Input.svelte';
  import Segmented from '../components/Segmented.svelte';
  import Skeleton from '../components/Skeleton.svelte';
  import Spinner from '../components/Spinner.svelte';
  import { date, decimal, int, percent } from '../format';
  import type { Simulation, Source } from './simulation.svelte';

  let {
    sim,
    source = $bindable(),
    guardrails,
    nodeTitle,
    onrerun,
    ontrace,
  }: {
    sim: Simulation;
    source: Source;
    guardrails: Guardrails | null;
    nodeTitle: (id: string) => string;
    onrerun: () => void;
    ontrace: () => void;
  } = $props();

  let now = $state(Date.now());
  onMount(() => {
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });

  let kind = $state<'real' | 'simulator'>(source.kind);
  let profiles = $state(String(source.kind === 'simulator' ? source.profiles : 1000));
  let seed = $state(String(source.kind === 'simulator' ? source.seed : 42));
  const profilesErr = $derived.by(() => {
    const n = Number(profiles);
    return Number.isInteger(n) && n >= 10 && n <= 5000 ? null : 'Between 10 and 5,000.';
  });

  function apply() {
    if (kind === 'real') source = { kind: 'real' };
    else if (!profilesErr && Number.isInteger(Number(seed))) source = { kind: 'simulator', profiles: Number(profiles), seed: Number(seed) };
  }

  const r: SimulationResult | null = $derived(sim.result);
  const age = $derived(sim.updatedAt ? Math.max(0, Math.round((now - sim.updatedAt) / 1000)) : null);
  const maxReason = $derived(Math.max(1, ...(r?.suppression_reasons.map((x) => x.count) ?? [1]), r?.totals.deferred ?? 0));

  function reasonLabel(reason: string): string {
    if (reason === 'frequency_cap') {
      const c = guardrails?.frequency_cap;
      return c ? `Frequency cap ${c.max_messages} / ${c.window_hours} h` : 'Frequency cap';
    }
    return { no_contact: 'No contact address', unsubscribed: 'Unsubscribed', render_error: 'Template failed to render' }[reason] ?? reason;
  }
  const quiet = $derived(guardrails?.quiet_hours.enabled ? `Quiet hours ${guardrails.quiet_hours.start} to ${guardrails.quiet_hours.end} (deferred)` : 'Deferred by quiet hours');

  function pt(x: number): string {
    return `${x >= 0 ? '+' : ''}${decimal(x * 100, 1)}`;
  }
</script>

<aside class="flex w-[296px] shrink-0 flex-col gap-3 overflow-y-auto border-l border-line bg-surface p-4" aria-labelledby="sim-h">
  <div class="flex items-center gap-2">
    <h2 id="sim-h" class="text-base font-semibold">Simulation</h2>
    <span class="flex-1"></span>
    <span role="status" class="flex items-center gap-1.5 text-xs">
      {#if sim.error}
        <span class="h-2 w-2 rounded-full bg-warn" aria-hidden="true"></span><span class="text-warn-ink">Out of date</span>
      {:else if sim.running || (sim.stale && !r)}
        <Spinner /><span class="text-ink-2">Updating...</span>
      {:else if sim.stale}
        <span class="text-ink-2">Updating...</span>
      {:else if r}
        <span class="h-2 w-2 rounded-full bg-ok" aria-hidden="true"></span>
        <span class="text-ok-ink">Updated <span class="num" aria-hidden="true">{age ?? 0} s ago</span><span class="sr-only">just now</span></span>
      {/if}
    </span>
  </div>

  <Segmented label="Simulation source" options={[{ value: 'real', label: 'Real events, 14 d' }, { value: 'simulator', label: 'Simulator' }]} bind:value={kind} onchange={apply} />

  {#if kind === 'simulator'}
    <div class="grid grid-cols-[1fr_1fr_auto] items-end gap-2">
      <Input label="Profiles" numeric bind:value={profiles} error={profilesErr} inputmode="numeric" onchange={apply} />
      <Input label="Seed" numeric bind:value={seed} inputmode="numeric" onchange={apply} />
      <Button aria-label="Shuffle seed" onclick={() => { seed = String(Math.floor(Math.random() * 100_000)); apply(); }}>
        <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true"><path d="M2 4h3l6 8h3M2 12h3l6-8h3M12 2l2 2-2 2M12 10l2 2-2 2" /></svg>
      </Button>
    </div>
  {/if}

  {#if sim.error}
    <ErrorState compact message="Simulation failed: {sim.error} Your draft is safe." />
    <Button size="sm" onclick={onrerun}>Run again</Button>
  {/if}

  {#if r}
    <p class="text-xs text-ink-2">
      {#if source.kind === 'real'}
        Replaying {date(r.meta.window_from)} to {date(r.meta.window_to)}: <span class="num">{int(r.meta.events_replayed)}</span> events for
        <span class="num">{int(r.meta.profiles_replayed)}</span>{#if r.meta.profiles_replayed < r.meta.profiles_total} of <span class="num">{int(r.meta.profiles_total)}</span>{/if} profiles. Counts update as you edit.
      {:else}
        Simulated <span class="num">{int(r.meta.profiles_replayed)}</span> profiles, <span class="num">{int(r.meta.events_replayed)}</span> events. Same seed, same result.
      {/if}
    </p>
    <dl class="grid grid-cols-2 gap-2 {sim.error ? 'opacity-60' : ''}">
      {#each [['Entered', r.totals.entered], ['Converted', r.totals.converted], ['Sent', r.totals.sent]] as [k, v] (k)}
        <div class="rounded-md bg-surface-2 px-3 py-2"><dt class="text-xs text-ink-2">{k}</dt><dd class="num text-lg font-semibold">{int(v as number)}</dd></div>
      {/each}
      <div class="rounded-md bg-suppressed-soft px-3 py-2"><dt class="text-xs text-ink-2">Suppressed</dt><dd class="num text-lg font-semibold">{int(r.totals.suppressed)}</dd></div>
    </dl>

    <h3 class="u-section-h mb-0">Why suppressed</h3>
    {#if r.suppression_reasons.length === 0 && r.totals.deferred === 0}
      <p class="text-xs text-ink-3">Nothing suppressed or deferred.</p>
    {:else}
      <ul class="flex flex-col gap-2.5">
        {#each r.suppression_reasons as s (s.reason)}
          <li>
            <div class="flex justify-between text-sm"><span>{reasonLabel(s.reason)}</span><span class="num">{int(s.count)}</span></div>
            <div class="mt-1 h-1.5 rounded-full bg-suppressed-soft"><div class="h-full rounded-full bg-suppressed" style="width:{(s.count / maxReason) * 100}%"></div></div>
          </li>
        {/each}
        {#if r.totals.deferred > 0}
          <li>
            <div class="flex justify-between text-sm"><span>{quiet}</span><span class="num">{int(r.totals.deferred)}</span></div>
            <div class="mt-1 h-1.5 rounded-full bg-surface-2"><div class="h-full rounded-full bg-edge" style="width:{(r.totals.deferred / maxReason) * 100}%"></div></div>
          </li>
        {/if}
      </ul>
    {/if}

    {#each r.holdouts as hd (hd.node_id)}
      {@const u = hd.uplift}
      <section class="rounded-md border border-line p-3" aria-label="Holdout uplift for {nodeTitle(hd.node_id)}">
        <h3 class="text-xs text-ink-2">Holdout uplift · {nodeTitle(hd.node_id)}</h3>
        {#if u}
          {@const lo = Math.min(u.ci_low, 0) - 0.02}
          {@const hi = Math.max(u.ci_high, 0) + 0.02}
          {@const pos = (v: number) => ((v - lo) / (hi - lo)) * 100}
          <p class={u.sufficient_data ? '' : 'opacity-60'}>
            <span class="num text-lg font-semibold {u.ci_low > 0 ? 'text-ok-ink' : 'text-ink'}">{pt(u.estimate)} pt</span>
            <span class="text-xs text-ink-2">95% CI {pt(u.ci_low)} to {pt(u.ci_high)}</span>
          </p>
          <div class="relative my-2 h-3 {u.sufficient_data ? '' : 'opacity-60'}" role="img" aria-label="95% interval from {pt(u.ci_low)} to {pt(u.ci_high)} points; zero marked">
            <div class="absolute left-0 right-0 top-1/2 h-px bg-line-strong"></div>
            <div class="absolute top-0 h-3 w-px bg-ink-2" style="left:{pos(0)}%" title="zero"></div>
            <div class="absolute top-[3px] h-1.5 rounded-full border border-ok bg-ok-soft" style="left:{pos(u.ci_low)}%;width:{pos(u.ci_high) - pos(u.ci_low)}%"></div>
            <div class="absolute top-0 h-3 w-0.5 bg-ok" style="left:{pos(u.estimate)}%"></div>
          </div>
          <p class="text-xs text-ink-2">
            Treated <span class="num">{percent(hd.treat.rate, 1)}</span>, held out <span class="num">{percent(hd.held.rate, 1)}</span> (n = <span class="num">{int(hd.held.profiles)}</span>)
          </p>
          {#if !u.sufficient_data}<p class="mt-1 text-xs text-warn-ink">Not enough data yet: an arm has fewer than 30 profiles.</p>{/if}
        {:else}
          <p class="mt-1 text-xs text-ink-2">No uplift yet: the journey needs a goal and both arms need profiles. Treated <span class="num">{int(hd.treat.profiles)}</span>, held <span class="num">{int(hd.held.profiles)}</span>.</p>
        {/if}
      </section>
    {/each}
  {:else if !sim.error}
    <div class="flex flex-col gap-2" aria-busy="true" aria-label="Loading simulation">
      <Skeleton width="90%" /><Skeleton width="70%" />
      <div class="grid grid-cols-2 gap-2">
        {#each [0, 1, 2, 3] as i (i)}<div class="h-16 rounded-md bg-surface-2"></div>{/each}
      </div>
    </div>
  {/if}

  <div class="mt-auto pt-3">
    <button type="button" class="text-sm font-medium text-accent-ink underline-offset-2 hover:underline" aria-keyshortcuts="T" onclick={ontrace}>Open a profile's trace (T)</button>
  </div>
</aside>
