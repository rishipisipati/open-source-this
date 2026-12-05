<script lang="ts">
  import type { Regression, Table } from '../../api/types';
  import { fmt } from '../../graph/num';
  import Segmented from '../Segmented.svelte';
  import Badge from '../Badge.svelte';

  // Fit summary for a regression row: parameters, R², residuals and how Levenberg-Marquardt got there.
  let { model, reg, table }: { model: string; reg: Regression; table?: Table } = $props();
  let tab = $state<'fit' | 'residuals' | 'how'>('fit');
  let showAll = $state(false);

  const r2 = $derived(reg.r2);
  const tone = $derived(r2 == null ? 'neutral' : r2 >= 0.95 ? 'ok' : r2 < 0.8 ? 'warn' : 'neutral');
  const STOP: Record<string, string> = {
    step_tolerance: 'converged (step < 1e-10)',
    gradient_tolerance: 'converged (gradient ~ 0)',
    max_iterations: 'stopped at the iteration limit',
    singular: 'stopped: the problem is singular',
    deadline: 'stopped at the time limit',
  };
  // Residual rows: pair returned residuals with the table's used rows (cells present in both columns).
  const resRows = $derived.by(() => {
    const cols = table?.columns ?? [];
    const lhs = model.split('~')[0]?.trim();
    const yc = cols.find((c) => c.name === lhs) ?? cols[1];
    const xc = cols.find((c) => c !== yc) ?? cols[0];
    const used: { x: number | null; y: number }[] = [];
    if (xc && yc) {
      const n = Math.max(xc.values.length, yc.values.length);
      for (let i = 0; i < n; i++) {
        const x = xc.values[i];
        const y = yc.values[i];
        if (x != null && y != null) used.push({ x, y });
      }
    }
    const aligned = used.length === reg.residuals.length;
    return reg.residuals.map((r, i) => {
      const u = aligned ? used[i] : undefined;
      return { i, x: u?.x ?? null, y: u?.y ?? null, pred: u ? u.y - r : null, r };
    });
  });
  const shown = $derived(showAll ? resRows : resRows.slice(0, 5));
  const start = $derived(Object.entries(reg.explain.start).map(([k, v]) => `${k}=${fmt(v, 3)}`).join(', '));
</script>

{#if !reg.converged}
  <div class="mt-2 rounded-[10px] bg-danger-soft p-3 text-sm text-danger-ink" role="status">
    Fit did not converge after {reg.iterations} iterations. Try a closer starting guess by adding sliders.
  </div>
{/if}
<section class="mt-2 rounded-[10px] bg-surface-2 p-3" aria-label="Regression {model}" data-testid="regression-card">
  <div class="flex items-start justify-between gap-3">
    <div class="min-w-0">
      <p class="num truncate text-sm font-semibold">{model}</p>
      <ul class="mt-2 flex flex-wrap gap-1.5">
        {#each Object.entries(reg.params) as [k, v] (k)}
          <li class="num rounded-sm border border-line bg-surface px-2 py-0.5 text-sm"><span class="text-ink-3">{k}</span>&nbsp;&nbsp;{fmt(v, 4)}</li>
        {/each}
      </ul>
    </div>
    <div class="shrink-0 rounded-md border border-line bg-surface px-3 py-1.5 text-right">
      <p class="num text-lg font-semibold leading-6">R² {r2 == null ? 'n/a' : fmt(r2, 4)}</p>
      {#if r2 != null}<Badge tone={tone}>{r2 >= 0.95 ? 'Strong fit' : r2 < 0.8 ? 'Weak fit' : 'Fair fit'}</Badge>{/if}
    </div>
  </div>
  <div class="mt-3">
    <Segmented
      label="Regression details"
      size="sm"
      bind:value={tab}
      options={[
        { value: 'fit', label: 'Fit' },
        { value: 'residuals', label: 'Residuals' },
        { value: 'how', label: 'How it was found' },
      ]}
    />
  </div>
  {#if tab === 'fit'}
    <p class="mt-2 text-xs text-ink-2">RMSE <span class="num">{fmt(reg.rmse, 4)}</span> over <span class="num">{reg.residuals.length}</span> points.</p>
  {:else if tab === 'residuals'}
    <table class="mt-2 w-full text-xs">
      <thead>
        <tr class="text-ink-3">
          <th scope="col" class="h-7 text-right font-semibold">x</th>
          <th scope="col" class="text-right font-semibold">y</th>
          <th scope="col" class="text-right font-semibold">predicted</th>
          <th scope="col" class="text-right font-semibold">residual</th>
        </tr>
      </thead>
      <tbody>
        {#each shown as r (r.i)}
          <tr class="border-t border-line">
            <td class="num h-7 text-right">{r.x == null ? '-' : fmt(r.x, 3)}</td>
            <td class="num text-right">{r.y == null ? '-' : fmt(r.y, 3)}</td>
            <td class="num text-right">{r.pred == null ? '-' : fmt(r.pred, 3)}</td>
            <td class="num text-right">{fmt(r.r, 4)}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    {#if resRows.length > 5}
      <button type="button" class="mt-1 text-xs font-semibold text-accent-ink hover:underline" onclick={() => (showAll = !showAll)}>
        {showAll ? 'Show fewer' : `Show all ${resRows.length}`}
      </button>
    {/if}
  {:else}
    <p class="mt-2 text-xs text-ink-2">
      Levenberg-Marquardt, start {start || 'all 1'}, {reg.iterations} iterations, {STOP[reg.explain.stop_reason] ?? reg.explain.stop_reason}.
      {#if reg.explain.note}<span class="block pt-1">{reg.explain.note}</span>{/if}
    </p>
  {/if}
</section>
