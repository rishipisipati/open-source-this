<script lang="ts">
  import type { S } from '../api/client';
  import { sha7, dateTime, duration } from '../format';
  import { ui } from '../state/ui.svelte';
  let { pair }: { pair: S['EvidencePair'] } = $props();
</script>

<article
  class="overflow-hidden rounded-[8px] border border-border"
  aria-label="Evidence on commit {sha7(pair.sha)}"
>
  <header class="mono border-b border-border bg-surface-2 px-3 py-1.5 text-xs text-muted">
    <span class="text-text">{sha7(pair.sha)}</span> · {pair.branch} · {pair.attempts} attempts
  </header>
  <div class="grid grid-cols-1 sm:grid-cols-2">
    {#each [{ s: pair.pass, k: 'pass' }, { s: pair.fail, k: 'fail' }] as side (side.k)}
      <div class="border-border px-3 py-2 sm:[&:last-child]:border-l max-sm:[&:last-child]:border-t">
        <div class="mb-1 text-xs font-semibold" style="color:var(--s-{side.k})">
          <span aria-hidden="true">{side.k === 'pass' ? '●' : '■'}</span>
          {side.k}
        </div>
        <dl class="mono grid grid-cols-[auto_1fr] gap-x-3 text-xs">
          <dt class="text-muted">run</dt>
          <dd>{side.s.ci_run_id} · attempt {side.s.attempt}</dd>
          <dt class="text-muted">at</dt>
          <dd>{dateTime(side.s.at)}</dd>
          <dt class="text-muted">took</dt>
          <dd>{duration(side.s.duration_ms)}</dd>
        </dl>
        <button class="link mt-1 text-xs" onclick={() => ui.openRun(side.s.run_id)}>Open run</button>
      </div>
    {/each}
  </div>
  <footer class="border-t border-border px-3 py-1.5 text-xs text-muted">
    Same commit, different result.
  </footer>
</article>
