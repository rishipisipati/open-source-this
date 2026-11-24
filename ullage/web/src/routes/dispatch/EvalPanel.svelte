<script lang="ts">
  import type { Evaluation } from '../../lib/api/types';
  import { chips } from './board';

  let {
    title,
    evaluation,
    pending,
    failed,
    evaluatedAt,
    compact = false,
  }: { title: string; evaluation: Evaluation | null; pending: boolean; failed: boolean; evaluatedAt: number; compact?: boolean } = $props();

  const list = $derived(evaluation ? chips(evaluation) : []);
  const blocking = $derived(evaluation?.issues.filter((i) => i.blocking) ?? []);
  const other = $derived(evaluation?.issues.filter((i) => !i.blocking) ?? []);
  let tick = $state(Date.now());
  $effect(() => {
    const t = setInterval(() => (tick = Date.now()), 500);
    return () => clearInterval(t);
  });
  const ago = $derived(evaluatedAt ? Math.max(0, (tick - evaluatedAt) / 1000) : null);
</script>

<div class="u-evp {compact ? 'w-64' : 'w-72'}" data-testid="eval-panel">
  <div class="border-b border-line pb-2">
    <p class="text-xs font-semibold text-ink">{title}</p>
    <p class="text-2xs text-ink-3">
      {#if pending}checking…{:else if failed}check unavailable{:else if ago != null}evaluated {ago < 1 ? ago.toFixed(1) : Math.round(ago)} s ago{/if}
    </p>
  </div>
  {#if failed && !pending}
    <p class="py-2 text-xs text-ink-2"><span class="u-pill u-sev-none mr-1"><i aria-hidden="true"></i>Check unavailable</span></p>
  {:else if !evaluation}
    <div class="flex flex-col gap-2 py-1" aria-busy="true">
      {#each [0, 1, 2, 3] as i (i)}<span class="u-skel u-shimmer h-8! w-full"></span>{/each}
    </div>
  {:else}
    <ul class="flex flex-col gap-2 {pending ? 'u-shimmer opacity-50' : ''}">
      {#each list as c (c.key)}
        <li class="flex flex-col gap-0.5" data-chip={c.key} data-severity={c.severity}>
          <span class="u-pill u-sev-{c.severity} w-max font-sans text-[11px]"><i aria-hidden="true"></i>{c.label}</span>
          <span class="num text-xs text-ink">{c.text}</span>
        </li>
      {/each}
    </ul>
    {#if blocking.length || other.length}
      <ul class="mt-1 flex flex-col gap-1 border-t border-line pt-2 text-2xs">
        {#each blocking as i (i.code)}<li class="font-semibold text-danger-ink">Blocked: {i.message}</li>{/each}
        {#each other as i (i.code)}<li class="text-ink-2">{i.message}</li>{/each}
      </ul>
    {/if}
  {/if}
</div>

<style>
  .u-evp {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    background: var(--u-surface);
    border: 1px solid var(--u-line-strong);
    border-radius: var(--radius-md);
    box-shadow: var(--shadow-3);
  }
</style>
