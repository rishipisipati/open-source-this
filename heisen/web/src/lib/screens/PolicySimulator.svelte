<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { PolicySim, Win } from '../state/policy.svelte';
  import { WINDOWS } from '../state/policy.svelte';
  import { num, pct, minutes, plural, suiteShort } from '../format';
  import Slider from '../ui/Slider.svelte';
  import Segmented from '../ui/Segmented.svelte';

  let {
    sim,
    onpick,
    highlight = null,
    footer,
    idPrefix = 'sim',
    listMax = 'none',
  }: {
    sim: PolicySim;
    onpick?: (testId: number) => void;
    highlight?: number | null;
    footer?: Snippet;
    idPrefix?: string;
    listMax?: string;
  } = $props();

  const r = $derived(sim.result);
  const imp = $derived(r?.impact);
  const ins = $derived(r?.changes.filter((c) => c.change === 'in').length ?? 0);
  const outs = $derived(r?.changes.filter((c) => c.change === 'out').length ?? 0);
  const summary = $derived(
    imp
      ? `${plural(imp.would_quarantine, 'test')} would be quarantined, ${plural(imp.risk_hidden_failures, 'risk')}.`
      : '',
  );
  const dash = '–';
</script>

<div class="relative flex min-h-0 flex-1 flex-col">
  {#if sim.pending && r}<div class="indet" aria-hidden="true"></div>{/if}
  <div class="space-y-4 px-4 pt-4 pb-4">
    <Slider
      id="{idPrefix}-flip"
      label="Min flip rate"
      bind:value={sim.flip}
      min={1}
      max={50}
      unit="percent"
      suffix="%"
    />
    <Slider
      id="{idPrefix}-pairs"
      label="Min evidence pairs"
      bind:value={sim.pairs}
      min={1}
      max={10}
      unit="pairs"
    />
    <div class="field">
      <span class="text-[13px] text-muted" id="{idPrefix}-win-l">Window</span>
      <Segmented
        full
        label="Simulation window"
        options={WINDOWS.map((w) => ({ value: w, label: `${w}d` }))}
        value={sim.win}
        onchange={(v: Win) => (sim.win = v)}
      />
    </div>
  </div>

  <div class="tiles px-4 pb-4" class:stale={sim.pending && r}>
    <div class="tile">
      <div class="caps">Quarantined</div>
      <div class="v mono">
        {imp ? num(imp.would_quarantine) : dash}
        {#if imp && imp.delta !== 0}<span class="ml-1 text-xs" style="color:var(--s-pass)">
            {imp.delta > 0 ? '+' : ''}{imp.delta}
          </span>{/if}
      </div>
    </div>
    <div class="tile">
      <div class="caps">Re-runs saved</div>
      <div class="v mono">{imp ? num(imp.reruns_saved) : dash}</div>
    </div>
    <div class="tile">
      <div class="caps">CI min saved</div>
      <div class="v mono">{imp ? num(minutes(imp.ci_ms_saved)) : dash}</div>
    </div>
    <div class="tile risk">
      <div class="caps" style="color:var(--s-broken)">Risk: hidden fails</div>
      <div class="v mono">
        {#if !imp}{dash}{:else if imp.risk_hidden_failures === 0}0<span class="ml-1.5 text-xs text-muted">
            nothing hidden
          </span>{:else}{num(imp.risk_hidden_failures)}{/if}
      </div>
    </div>
  </div>

  {#if sim.error}
    <p
      class="mx-4 mb-3 rounded-[7px] border border-fail bg-fail-soft px-3 py-2 text-xs text-text"
      role="alert"
    >
      Preview failed. Showing the previous result.
      <button class="link font-medium" onclick={() => sim.run()}>Retry</button>
    </p>
  {/if}
  <p class="sr-only" aria-live="polite">{summary}</p>

  <div class="flex min-h-0 flex-1 flex-col border-t border-border">
    <div class="caps flex justify-between px-4 pt-3 pb-1.5">
      <span>Would change</span><span class="mono">{ins} in · {outs} out</span>
    </div>
    <ul
      class="list min-h-[96px] flex-1 px-2 pb-2"
      style="max-height:{listMax}"
      class:stale={sim.pending && r}
      aria-label="Tests the policy would change"
    >
      {#if r && r.changes.length === 0}
        <li class="px-2 py-3 text-xs text-muted">Nothing changes with these thresholds.</li>
      {/if}
      {#each r?.changes ?? [] as c (c.test_id)}
        {@const risk = c.risk_hidden_failures > 0}
        <li>
          <button
            class="item"
            class:sel={highlight === c.test_id}
            onclick={() => onpick?.(c.test_id)}
            title="{c.suite} › {c.name}"
          >
            <span
              class="tag mono"
              style="background:var(--h-{risk
                ? 'broken'
                : c.change === 'out'
                  ? 'skipped'
                  : 'quarantined'}-soft);color:var(--s-{risk
                ? 'broken'
                : c.change === 'out'
                  ? 'muted'
                  : 'quarantined'})"
            >
              {risk ? '! risk' : c.change === 'in' ? '+ in' : c.change === 'out' ? '− out' : '= stay'}
            </span>
            <span class="min-w-0 flex-1 truncate">{suiteShort(c.suite)} › {c.name}</span>
            <span class="mono shrink-0 text-xs text-muted">
              {risk ? `${c.risk_hidden_failures} real` : pct(c.flip_rate)}
            </span>
          </button>
        </li>
      {/each}
    </ul>
  </div>
  {#if footer}
    <div class="flex gap-2 border-t border-border px-4 py-3">{@render footer()}</div>
  {/if}
</div>

<style>
  .tiles {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
    transition: opacity 0.12s var(--ease-out);
  }
  .stale {
    opacity: 0.6;
  }
  .tile {
    border: 1px solid var(--h-border);
    border-radius: 8px;
    padding: 8px 10px;
    background: var(--h-surface-2);
    min-width: 0;
  }
  .tile .v {
    font-size: 20px;
    line-height: 28px;
  }
  .tile.risk {
    border-color: var(--h-broken);
    background: var(--h-broken-soft);
  }
  .list {
    overflow-y: auto;
    transition: opacity 0.12s var(--ease-out);
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    text-align: left;
    padding: 4px 8px;
    border-radius: 6px;
    font-size: 13px;
  }
  .item:hover {
    background: var(--h-surface-2);
  }
  .item.sel {
    background: var(--h-accent-soft);
  }
  .tag {
    flex-shrink: 0;
    font-size: 11px;
    padding: 0 6px;
    border-radius: 999px;
    line-height: 18px;
  }
</style>
