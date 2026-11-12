<script lang="ts">
  import { ws } from '../workspace.svelte';

  const money = (n: number) => '$' + Math.round(n).toLocaleString('en-US');
  const budget = $derived(ws.doc.location.weeklyBudget);
  const budgetPct = $derived(ws.cost / budget);
  const laborPct = $derived(ws.sales ? ws.cost / ws.sales : 0);
  const errs = $derived(ws.violations.filter((v) => v.severity === 'error').length);
  const warns = $derived(ws.violations.filter((v) => v.severity === 'warn').length);
  const shortHours = $derived(ws.gaps.reduce((a, g) => a + ((g.end - g.start) / 60) * g.short, 0));
</script>

<section class="panel grid grid-cols-2 divide-line sm:grid-cols-3 lg:grid-cols-5 lg:divide-x" aria-label="Week summary">
  <div class="kpi">
    <div class="eyebrow">Forecast sales</div>
    <div class="value num">{money(ws.sales)}</div>
    <div class="sub">{Math.round(ws.transactions.reduce((a, b) => a + b, 0)).toLocaleString()} transactions</div>
  </div>
  <div class="kpi">
    <div class="eyebrow">Labor cost</div>
    <div class="value num">{money(ws.cost)} <span class="text-[12px] font-normal text-muted">of {money(budget)}</span></div>
    <div class="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-sunk" role="meter" aria-valuemin="0" aria-valuemax="100" aria-valuenow={Math.round(budgetPct * 100)} aria-label="Budget used">
      <div class="h-full rounded-full transition-all {budgetPct > 1 ? 'bg-short' : budgetPct > 0.92 ? 'bg-warn' : 'bg-ok'}" style="width:{Math.min(100, budgetPct * 100)}%"></div>
    </div>
  </div>
  <div class="kpi">
    <div class="eyebrow">Labor % of sales</div>
    <div class="value num {laborPct > 0.32 ? 'text-short' : ''}">{(laborPct * 100).toFixed(1)}%</div>
    <div class="sub">{ws.hours.toFixed(1)} scheduled hours</div>
  </div>
  <div class="kpi">
    <div class="eyebrow">Coverage</div>
    <div class="value num">{(ws.coverageScore * 100).toFixed(1)}%</div>
    <div class="sub">{shortHours ? `${shortHours.toFixed(1)} person-hours short` : 'Every half-hour staffed'}</div>
  </div>
  <button class="kpi text-left hover:bg-sunk/60" onclick={() => (ws.view = 'rules')}>
    <div class="eyebrow">Rule checks</div>
    <div class="value flex items-center gap-3">
      <span class="num inline-flex items-center gap-1.5"><span class="size-2.5 rounded-full bg-short"></span>{errs}</span>
      <span class="num inline-flex items-center gap-1.5"><span class="size-2.5 rounded-sm bg-warn"></span>{warns}</span>
    </div>
    <div class="sub">{errs ? 'Errors block a clean publish' : warns ? 'Warnings to review' : 'All clear'}</div>
  </button>
</section>

<style>
  .kpi { padding: 12px 16px; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .value { font-size: 20px; font-weight: 600; letter-spacing: -0.01em; line-height: 1.25; }
  .sub { font-size: 12px; color: var(--muted); }
</style>
