<script lang="ts">
  import type { Schemas } from '../api/client';
  import { ringLabel } from '../format';
  import Icon from './Icon.svelte';

  let { rollout }: { rollout: Schemas['Rollout'] } = $props();
  const order: Schemas['Ring'][] = ['canary', 'early', 'broad'];
  const rings = $derived(order.map((r) => rollout.rings.find((x) => x.ring === r)).filter((r): r is Schemas['RingProgress'] => !!r));

  // failure-rate display is presentation of API counts (failed / ring size), not breaker logic
  const failPct = (r: Schemas['RingProgress']) => (r.device_count ? (r.failed / r.device_count) * 100 : 0);
  const w = (n: number, total: number) => (total ? (n / total) * 100 : 0);
  function prevName(i: number) {
    return i > 0 ? ringLabel[rings[i - 1].ring] : '';
  }
</script>

<div class="lanes">
  {#each rings as r, i (r.ring)}
    {@const fp = failPct(r)}
    <div
      class="lane s-{r.state}"
      role="group"
      aria-label="{ringLabel[r.ring]} ring, {r.installed} of {r.device_count} installed, {r.failed} failed"
    >
      <div class="left">
        <span class="name">
          {#if r.state === 'completed'}<Icon name="check" size={14} class="ok" />{/if}
          {ringLabel[r.ring]}
        </span>
        <span class="sub">{r.share_pct}% · {r.device_count} devices</span>
      </div>
      <div class="mid">
        <div
          class="bar"
          role="progressbar"
          aria-label="{ringLabel[r.ring]} installed"
          aria-valuemin="0"
          aria-valuemax={r.device_count}
          aria-valuenow={r.installed}
        >
          <span class="seg inst" style="width: {w(r.installed, r.device_count)}%"></span>
          <span class="seg fail" style="width: {w(r.failed, r.device_count)}%"></span>
          {#if r.state === 'running'}<span class="edge" style="left: {w(r.installed + r.failed, r.device_count)}%"></span>{/if}
          {#if r.state === 'waiting'}<span class="wait">Starts after {prevName(i) || 'approval'}</span>{/if}
        </div>
        <div class="gauge" aria-hidden="true">
          <span class="gfill" class:over={fp > r.failure_threshold_pct} style="width: {Math.min(100, (fp / Math.max(r.failure_threshold_pct * 2, 1)) * 100)}%"></span>
          <span class="tick" style="left: 50%"></span>
        </div>
      </div>
      <div class="right tabular">
        <span><b>{r.installed}</b> / {r.device_count} installed</span>
        <span class="f" class:over={fp > r.failure_threshold_pct}>
          {r.failed} failed ({fp.toFixed(1)}% of {r.failure_threshold_pct}% limit)
        </span>
      </div>
    </div>
  {/each}
</div>

<style>
  .lanes { display: flex; flex-direction: column; gap: 14px; }
  .lane { display: grid; grid-template-columns: 120px 1fr 230px; gap: 16px; align-items: start; }
  .left { display: flex; flex-direction: column; padding-top: 4px; }
  .name { font-weight: 600; display: inline-flex; align-items: center; gap: 4px; }
  .name :global(.ok) { color: var(--ok); }
  .sub { color: var(--fg-subtle-text); font-size: var(--text-xs); }
  .bar {
    position: relative; height: 28px; border-radius: var(--radius-sm); background: var(--lane-pending); overflow: hidden; display: flex;
  }
  .seg { display: block; height: 100%; transition: width var(--duration-slow) var(--ease-out); }
  .inst { background: var(--lane-installed); }
  .fail { background: var(--lane-failed); }
  .edge { position: absolute; top: 0; bottom: 0; width: 2px; margin-left: -1px; background: var(--fg); animation: shimmer 1.4s ease-in-out infinite; }
  .s-waiting .bar { background: transparent; outline: 1px dashed var(--line-strong); outline-offset: -1px; }
  .wait { position: absolute; inset: 0; display: flex; align-items: center; padding-left: 10px; color: var(--fg-subtle-text); font-size: var(--text-xs); }
  .s-halted .bar { outline: 2px solid var(--crit); outline-offset: 1px; }
  .gauge { position: relative; height: 4px; margin-top: 6px; background: var(--surface-3); border-radius: 2px; width: 120px; }
  .gfill { display: block; height: 100%; background: var(--warn); border-radius: 2px; transition: width var(--duration-slow); }
  .gfill.over { background: var(--crit); }
  .tick { position: absolute; top: -3px; width: 1.5px; height: 10px; background: var(--fg-muted); }
  .right { display: flex; flex-direction: column; align-items: flex-end; font-size: var(--text-xs); color: var(--fg-muted); padding-top: 2px; }
  .right b { color: var(--fg); font-weight: 600; font-size: var(--text-sm); }
  .f.over { color: var(--crit-fg); font-weight: 500; }
  @media (max-width: 900px) { .lane { grid-template-columns: 1fr; gap: 6px; } .right { align-items: flex-start; } }
  @media (prefers-reduced-motion: reduce) { .edge { animation: none; opacity: .7; } .seg { transition: none; } }
</style>
