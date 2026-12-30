<script lang="ts">
  // Renders any view-model Chart plus its table alternative.
  import { CHANNELS, type Chart } from '../lib/protocol';
  import { CHANNEL_LABEL, month, value } from '../lib/format';
  import BarChart from './BarChart.svelte';
  import ChannelChart from './ChannelChart.svelte';
  import HBars from './HBars.svelte';
  import LineChart from './LineChart.svelte';
  import Table from './Table.svelte';
  let { chart, label, table = true }: { chart: Chart; label: string; table?: boolean } = $props();

  const rows = $derived.by((): { head: string[]; rows: (string | number)[][]; numeric: number[] } => {
    switch (chart.type) {
      case 'bars':
        return { head: ['', 'Value'], rows: chart.bars.map((b) => [b.label, value(b.value, chart.unit)]), numeric: [1] };
      case 'split':
        return {
          head: ['', 'Value'],
          rows: [chart.left, chart.right].map((b) => [b.label, value(b.value, chart.unit)]),
          numeric: [1],
        };
      case 'series':
        return { head: ['Month', 'Value'], rows: chart.points.map((p) => [month(p.month), value(p.value, chart.unit)]), numeric: [1] };
      case 'channels': {
        const present = CHANNELS.map((c, i) => ({ c, i })).filter(({ i }) => chart.quarters.some((q) => q.counts[i]! > 0));
        return {
          head: ['Quarter', ...present.map(({ c }) => CHANNEL_LABEL[c])],
          rows: chart.quarters.map((q) => [q.quarter.replace('-', ' '), ...present.map(({ i }) => q.counts[i]!)]),
          numeric: present.map((_, k) => k + 1),
        };
      }
    }
  });
</script>

{#if chart.type === 'bars'}
  {#if chart.bars.length <= 3 || chart.bars.some((b) => b.label.length > 10)}
    <HBars bars={chart.bars} unit={chart.unit} {label} />
  {:else}
    <BarChart bars={chart.bars} unit={chart.unit} {label} />
  {/if}
{:else if chart.type === 'split'}
  <HBars bars={[chart.left, chart.right]} unit={chart.unit} {label} />
{:else if chart.type === 'series'}
  <LineChart points={chart.points} unit={chart.unit} marks={chart.marks} {label} />
{:else}
  <ChannelChart quarters={chart.quarters} {label} />
{/if}
{#if table}
  <details class="mt-3 text-sm">
    <summary class="text-muted">Show as table</summary>
    <div class="mt-2"><Table caption={label} head={rows.head} rows={rows.rows} numeric={rows.numeric} /></div>
  </details>
{/if}
