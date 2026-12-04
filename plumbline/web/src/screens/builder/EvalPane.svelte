<script lang="ts">
  import type { ExplainTrace, Stat } from '../../lib/api/client';
  import { explain } from '../../lib/explain.svelte';
  import { domainDot } from '../../lib/session.svelte';
  import { ago, f1, f2, pct } from '../../lib/format';
  import Button from '../../lib/components/Button.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import Skeleton from '../../lib/components/Skeleton.svelte';
  import StatusChip from '../../lib/components/StatusChip.svelte';
  import Gauge from './Gauge.svelte';
  import Histogram from './Histogram.svelte';
  import type { BuilderState } from './builder.svelte';

  let { b, now, onfocusitem }: { b: BuilderState; now: number; onfocusitem: (id: number) => void } = $props();
  const e = $derived(b.evaluation);
  const stale = $derived(b.evaluating || b.evalError);
  let paneEl = $state<HTMLElement | null>(null);
  export function focus() {
    paneEl?.querySelector<HTMLElement>('button, input')?.focus();
  }

  function show(s: Stat) {
    explain.show(s.trace, s.estimated ?? false);
  }
  // Explain the blueprint and difficulty blocks from the API rows themselves (no arithmetic here).
  function explainBlueprint() {
    if (!e) return;
    const t: ExplainTrace = {
      key: 'blueprint',
      label: 'Blueprint coverage',
      formula: 'target_count = largest-remainder rounding of weight × form length',
      inputs: e.blueprint.map((r) => ({ name: b.domains.find((d) => d.id === r.domain_id)?.name ?? `Domain ${r.domain_id}`, value: `${r.actual_count} of ${r.target_count}`, source: `target share ${pct(r.target_share)}` })),
      steps: e.blueprint.map((r) => `${b.domains.find((d) => d.id === r.domain_id)?.code ?? r.domain_id}: actual ${pct(r.actual_share)} vs target ${pct(r.target_share)}, delta ${r.delta > 0 ? '+' : ''}${r.delta}`),
      result: null,
      sentence: 'Each bar is the share of the form in that domain; the dark tick is the blueprint target.',
    };
    explain.show(t);
  }
  function explainDifficulty() {
    if (!e || !b.blueprint) return;
    explain.show({
      key: 'difficulty',
      label: 'Difficulty spread',
      formula: 'mean p = Σ p_i / k   (bank p, or domain prior when estimated)',
      inputs: [
        { name: 'Mean p', value: e.difficulty.mean_p ?? '—', source: 'evaluation' },
        { name: 'Items in band', value: `${e.difficulty.in_band_count} of ${e.item_count}`, source: `p ${b.blueprint.target_p_min}–${b.blueprint.target_p_max}` },
        { name: 'Estimated items', value: e.estimated_item_count, source: 'domain priors' },
      ],
      steps: e.difficulty.bins.map((x) => `${x.lo.toFixed(1)}–${x.hi.toFixed(1)}: ${x.count}`),
      result: e.difficulty.mean_p,
      sentence: `${e.difficulty.in_band_count} of ${e.item_count} items sit in the target difficulty band.`,
    });
  }
  const sevIcon = { blocking: 'alert', warning: 'warn', info: 'info' } as const;
  const sevCls = { blocking: 'text-danger', warning: 'text-warning', info: 'text-info' } as const;
  const scale = $derived(Math.max(0.3, ...(e?.blueprint ?? []).flatMap((r) => [r.actual_share, r.target_share])) * 1.15);
  const kr = $derived(e?.projected_kr20.value ?? null);
  const krTone = $derived(kr === null ? 'text-fg' : kr < 0.7 ? 'text-danger-fg' : kr < 0.8 ? 'text-warning-fg' : 'text-fg');
  const sliderPct = $derived(b.length ? (b.cut / b.length) * 100 : 0);
  function splitCodes(msg: string): { t: string; code: boolean }[] {
    return msg.split(/(PL-\d{4,})/).map((t) => ({ t, code: /^PL-\d{4,}$/.test(t) }));
  }
  const help = 'inline-flex size-6 items-center justify-center rounded-full text-fg-subtle hover:bg-surface-2 hover:text-fg';
</script>

<section bind:this={paneEl} aria-label="Live evaluation" class="flex min-h-0 flex-col border-l border-border bg-surface" data-pane="eval" data-testid="eval-pane">
  <div class="flex h-[52px] shrink-0 items-center gap-2 border-b border-border px-5">
    <span class="size-2 rounded-full {b.evalError ? 'bg-danger' : b.evaluating ? 'pl-pulse bg-accent' : 'bg-success'}" aria-hidden="true"></span>
    <h2 class="text-base font-semibold text-fg">Live evaluation</h2>
    <span class="ml-auto text-sm text-fg-muted" data-testid="eval-status">
      {#if b.evaluating}<span class="pl-pulse">Evaluating...</span>{:else if b.evaluatedAt}updated {ago(b.evaluatedAt, now)}{/if}
    </span>
  </div>

  <div class="min-h-0 flex-1 overflow-y-auto">
    {#if b.evalError}
      <div role="alert" class="m-4 flex items-start gap-2 rounded-md border border-danger bg-danger-soft p-3 text-sm text-danger-fg">
        <Icon name="alert" class="mt-0.5" />
        <span class="flex-1">Could not evaluate this draft. The numbers below are out of date.</span>
        <Button size="sm" onclick={() => b.evaluate()}>Retry</Button>
      </div>
    {/if}
    {#if !e}
      <div class="flex flex-col gap-5 p-5" aria-busy="true" aria-label="Loading evaluation">
        {#each [0, 1, 2, 3] as i (i)}<div class="flex flex-col gap-2"><Skeleton w="45%" /><Skeleton h={i === 2 ? 80 : 40} /></div>{/each}
      </div>
    {:else}
      <div class="transition-opacity duration-[var(--duration-base)] {stale ? 'opacity-60' : ''}">
        <!-- (a) blueprint -->
        <div class="border-b border-border px-5 py-3.5">
          <div class="mb-3 flex items-center"><h3 class="caps">Blueprint, actual vs target</h3><button type="button" class="ml-auto {help}" aria-label="Explain blueprint coverage" onclick={explainBlueprint}><Icon name="help" /></button></div>
          <ul class="flex flex-col gap-2">
            {#each e.blueprint as r (r.domain_id)}
              {@const d = b.domains.find((x) => x.id === r.domain_id)}
              <li class="grid grid-cols-[minmax(0,1fr)_88px_34px_34px] items-center gap-2 text-sm">
                <span class="flex min-w-0 items-center gap-2 text-fg"><span class="size-2.5 shrink-0 rounded-xs {domainDot(d?.position)}"></span><span class="truncate">{d?.name ?? r.domain_id}</span></span>
                <span
                  role="meter"
                  aria-valuenow={Math.round(r.actual_share * 100)}
                  aria-valuemin={0}
                  aria-valuemax={100}
                  aria-valuetext="{d?.name} {pct(r.target_share)} target, {pct(r.actual_share)} actual, {r.actual_count} of {r.target_count} items"
                  aria-label="{d?.name} coverage"
                  class="relative h-2.5 rounded-xs bg-surface-3"
                >
                  <span class="absolute inset-y-0 left-0 rounded-xs {domainDot(d?.position)}" style="width: {Math.min(100, (r.actual_share / scale) * 100)}%"></span>
                  <span class="absolute -top-1 -bottom-1 w-0.5 bg-chart-target" style="left: calc({(r.target_share / scale) * 100}% - 1px)"></span>
                </span>
                <span class="num text-right text-xs font-bold {r.delta === 0 ? 'text-fg' : 'text-warning-fg'}" title="{r.actual_count} of {r.target_count}">{pct(r.actual_share)}</span>
                <span class="num text-right text-xs text-fg-muted">{pct(r.target_share)}</span>
              </li>
            {/each}
          </ul>
        </div>

        <!-- (b) difficulty -->
        <div class="border-b border-border px-5 py-3.5">
          <div class="mb-2 flex items-center"><h3 class="caps">Difficulty (p) · mean <span class="num">{f2(e.difficulty.mean_p)}</span></h3><button type="button" class="ml-auto {help}" aria-label="Explain difficulty" onclick={explainDifficulty}><Icon name="help" /></button></div>
          <Histogram bins={e.difficulty.bins} bandMin={b.blueprint?.target_p_min ?? 0.4} bandMax={b.blueprint?.target_p_max ?? 0.85} />
          <table class="sr-only">
            <caption>Items per p-value bin</caption>
            <thead><tr><th scope="col">Bin</th><th scope="col">Items</th></tr></thead>
            <tbody>{#each e.difficulty.bins as x, i (i)}<tr><td>{x.lo.toFixed(1)} to {x.hi.toFixed(1)}</td><td>{x.count}</td></tr>{/each}</tbody>
          </table>
        </div>

        <!-- (c) reliability -->
        <div class="border-b border-border px-5 py-3.5">
          <div class="flex items-center gap-2">
            <h3 class="caps">Projected KR-20</h3>
            {#if e.estimated_item_count > 0}<StatusChip tone="estimated">{e.estimated_item_count} estimated</StatusChip>{/if}
            <button type="button" class="ml-auto {help}" aria-label="Explain KR-20" onclick={() => show(e.projected_kr20)}><Icon name="help" /></button>
          </div>
          <div class="mt-2 flex items-center gap-5">
            <Gauge value={kr} target={b.blueprint?.kr20_target ?? 0.85} />
            <div class="flex flex-col">
              <button type="button" class="num w-fit rounded-xs text-4xl font-semibold {krTone} hover:underline" onclick={() => show(e.projected_kr20)} aria-label="Projected KR-20 {f2(kr)}. Explain">{f2(kr)}</button>
              <span class="text-sm text-fg-muted">target <span class="num">{f2(b.blueprint?.kr20_target)}</span></span>
              <button type="button" class="mt-1 w-fit text-left text-xs text-fg-muted hover:text-fg hover:underline" onclick={() => show(e.projected_sd)}>SD <span class="num">{f2(e.projected_sd.value)}</span></button>
            </div>
          </div>
        </div>

        <!-- (d) cut score -->
        <div class="border-b border-border px-5 py-3.5">
          <div class="mb-3 flex items-center"><h3 class="caps"><label for="cut-slider">Cut score</label></h3><button type="button" class="ml-auto {help}" aria-label="Explain projected pass rate" onclick={() => show(e.projected_pass_rate)}><Icon name="help" /></button></div>
          <input
            id="cut-slider"
            type="range"
            min="0"
            max={b.length}
            step="1"
            value={b.cut}
            disabled={b.locked}
            oninput={(ev) => b.setCut(Number((ev.currentTarget as HTMLInputElement).value))}
            aria-valuetext="{b.cut} of {b.length}, {pct(b.length ? b.cut / b.length : 0)}, projected pass rate {pct(e.projected_pass_rate.value)}"
            class="pl-range w-full"
            style="--pct: {sliderPct}%"
          />
          <div class="mt-3 grid grid-cols-[1.25fr_1fr_1fr] gap-2">
            <div class="flex flex-col"><span class="text-sm text-fg-muted">Cut</span><span class="num text-2xl font-semibold whitespace-nowrap text-fg">{b.cut} / {b.length}</span></div>
            <div class="flex flex-col">
              <span class="text-sm text-fg-muted">Pass rate</span>
              <button type="button" class="num w-fit rounded-xs text-2xl font-semibold text-fg hover:underline" onclick={() => show(e.projected_pass_rate)} aria-label="Projected pass rate {pct(e.projected_pass_rate.value)}. Explain"
                >{pct(e.projected_pass_rate.value)}</button
              >
            </div>
            <div class="flex flex-col">
              <span class="text-sm text-fg-muted">Exp. mean</span>
              <button type="button" class="num w-fit rounded-xs text-2xl font-semibold text-fg hover:underline" onclick={() => show(e.expected_mean)} aria-label="Expected mean {f1(e.expected_mean.value)}. Explain"
                >{f1(e.expected_mean.value)}</button
              >
            </div>
          </div>
        </div>

        <!-- (e) violations -->
        <div class="px-5 py-3.5" data-testid="violations">
          <h3 class="caps mb-3">Violations · <span class="num">{e.violations.length}</span></h3>
          {#if e.violations.length === 0}
            <p class="flex items-center gap-2 text-sm text-success-fg"><Icon name="check" />No violations. This form can be published.</p>
          {:else}
            <ul class="flex flex-col gap-1">
              {#each e.violations as v, i (i)}
                <li>
                  <button
                    type="button"
                    class="flex w-full items-start gap-2.5 rounded-md px-1.5 py-1.5 text-left text-base text-fg hover:bg-surface-2 disabled:cursor-default disabled:hover:bg-transparent"
                    disabled={v.item_ids.length === 0}
                    onclick={() => v.item_ids[0] !== undefined && onfocusitem(v.item_ids[0])}
                  >
                    <span class="mt-0.5 {sevCls[v.severity]}"><Icon name={sevIcon[v.severity]} size={18} label={v.severity} /></span>
                    <span>{#each splitCodes(v.message) as part, j (j)}{#if part.code}<strong class="font-semibold">{part.t}</strong>{:else}{part.t}{/if}{/each}</span>
                  </button>
                </li>
              {/each}
            </ul>
          {/if}
          {#if !b.locked && b.blockers.length > 0}
            <p class="mt-3 text-sm text-danger-fg">Publish is off until {b.blockers.length} blocking issue{b.blockers.length === 1 ? ' is' : 's are'} resolved.</p>
          {/if}
        </div>
      </div>
    {/if}
  </div>
</section>

<style>
  .pl-range {
    appearance: none;
    height: 20px;
    background: transparent;
  }
  .pl-range::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 999px;
    background: linear-gradient(to right, var(--danger-soft) 0 var(--pct), var(--accent-soft) var(--pct) 100%);
  }
  .pl-range::-moz-range-track {
    height: 4px;
    border-radius: 999px;
    background: linear-gradient(to right, var(--danger-soft) 0 var(--pct), var(--accent-soft) var(--pct) 100%);
  }
  .pl-range::-webkit-slider-thumb {
    appearance: none;
    margin-top: -8px;
    width: 20px;
    height: 20px;
    border-radius: 999px;
    background: var(--accent);
    border: 3px solid var(--surface);
    box-shadow: 0 0 0 1.5px var(--accent);
  }
  .pl-range::-moz-range-thumb {
    width: 16px;
    height: 16px;
    border-radius: 999px;
    background: var(--accent);
    border: 3px solid var(--surface);
  }
  .pl-range:disabled::-webkit-slider-thumb {
    background: var(--fg-subtle);
    box-shadow: none;
  }
</style>
