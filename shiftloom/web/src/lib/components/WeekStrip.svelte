<script lang="ts">
  import { ws } from '../workspace.svelte';
  import { DAYS, type Day } from '../engine/types';
  import { dateLabel } from '../engine/time';

  /** Worst signed delta across roles per slot: negative = short. */
  function strip(d: number) {
    const req = ws.required[d];
    const cov = ws.cov[d];
    return req[0].map((_, s) => {
      let worst = Infinity;
      let over = 0;
      for (let r = 0; r < req.length; r++) {
        const delta = cov[r][s] - req[r][s];
        worst = Math.min(worst, delta);
        over = Math.max(over, delta);
      }
      return worst < 0 ? worst : over > 0 ? over : 0;
    });
  }
  const days = $derived(
    DAYS.map((name, d) => {
      const shifts = ws.doc.shifts.filter((s) => s.day === d);
      return {
        d: d as Day,
        name,
        date: dateLabel(ws.doc.weekStart, d),
        cells: strip(d),
        hours: shifts.reduce((a, s) => a + (s.end - s.start) / 60, 0),
        issues: ws.violations.filter((v) => v.day === d && v.severity !== 'info').length,
        tx: ws.transactions[d]
      };
    })
  );
  const peakTx = $derived(Math.max(...ws.transactions));
</script>

<div class="flex gap-1.5 overflow-x-auto pb-1" role="tablist" aria-label="Days of the week">
  {#each days as day (day.d)}
    {@const active = ws.day === day.d}
    <button
      role="tab"
      aria-selected={active}
      class="group min-w-[104px] flex-1 shrink-0 rounded-xl border p-2.5 text-left transition-all {active ? 'border-accent bg-surface shadow-[var(--shadow)]' : 'border-line bg-surface/60 hover:bg-surface'}"
      onclick={() => (ws.day = day.d)}
    >
      <div class="flex items-baseline justify-between gap-1">
        <span class="font-display text-[15px] font-bold {active ? 'text-accent' : ''}">{day.name}</span>
        <span class="text-[11px] text-muted">{day.date}</span>
      </div>
      <div class="mt-2 flex h-3.5 gap-px overflow-hidden rounded-[3px]" aria-hidden="true">
        {#each day.cells as c, i (i)}
          <span class="flex-1 {c < 0 ? 'bg-short' : c > 0 ? 'bg-over/50' : 'bg-ok/60'}" style:opacity={c < 0 ? Math.min(1, 0.55 + -c * 0.25) : 1}></span>
        {/each}
      </div>
      <div class="mt-1.5 flex items-center justify-between text-[11px] text-muted">
        <span class="num">{day.hours.toFixed(0)}h</span>
        <span class="h-1 flex-1 mx-2 rounded-full bg-sunk overflow-hidden"><span class="block h-full bg-faint/70" style="width:{(day.tx / peakTx) * 100}%"></span></span>
        {#if day.issues}<span class="num font-semibold text-warn">{day.issues}!</span>{:else}<span class="text-ok">✓</span>{/if}
      </div>
    </button>
  {/each}
</div>
