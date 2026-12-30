<script lang="ts">
  import ChartFrame from '../components/ChartFrame.svelte';
  import Heatmap from '../components/Heatmap.svelte';
  import HBars from '../components/HBars.svelte';
  import LineChart from '../components/LineChart.svelte';
  import Missing from '../components/Missing.svelte';
  import ScreenHead from '../components/ScreenHead.svelte';
  import Sentence from '../components/Sentence.svelte';
  import Table from '../components/Table.svelte';
  import { engine } from '../lib/engine.svelte';
  import { CHANNEL_LABEL, day, hour, num, pct } from '../lib/format';
  import type { Channel, ViewModel } from '../lib/protocol';
  import { ui } from '../lib/ui.svelte';
  let { view }: { view: ViewModel } = $props();
  const r = $derived(view.rhythm.data);
  let app = $state<'all' | Channel>('all');
  const heat = $derived(app === 'all' ? r?.heatmap : r?.byChannel.find((c) => c.channel === app)?.heatmap ?? r?.heatmap);
  const tz = $derived(view.settings.tz.replaceAll('_', ' '));
</script>

<ScreenHead title="Rhythm">
  <div class="mt-4 flex flex-wrap items-center gap-x-4 gap-y-2 text-sm">
    <button type="button" class="btn btn-secondary" onclick={() => (ui.timezoneOpen = true)}>Timezone: {tz}</button>
    <span>Travel shifts the hours.</span>
  </div>
</ScreenHead>

{#if engine.busy}<p class="mb-4 text-sm text-muted" role="status">Recounting for {tz}</p>{/if}

{#if !view.rhythm.available || !r || !heat}
  <Missing missing={view.rhythm.missing} text="No message times yet. Add a Facebook, Instagram or WhatsApp export." />
{:else}
  <ChartFrame title="When you are active" stat={r.stat}>
    {#if r.byChannel.length > 1}
      <fieldset class="mb-4 flex flex-wrap gap-x-4 gap-y-1 text-sm">
        <legend class="sr-only">App</legend>
        <label class="flex items-center gap-2"><input type="radio" autocomplete="off" name="app" value="all" bind:group={app} />All apps</label>
        {#each r.byChannel as c (c.channel)}
          <label class="flex items-center gap-2"><input type="radio" autocomplete="off" name="app" value={c.channel} bind:group={app} />{CHANNEL_LABEL[c.channel]}</label>
        {/each}
      </fieldset>
    {/if}
    <Heatmap data={heat} label="Your activity by weekday and hour, {app === 'all' ? 'all apps' : CHANNEL_LABEL[app]}" />
  </ChartFrame>

  <ChartFrame title="Late nights by year" stat={r.lateNight.stat}>
    <p class="mb-4 text-sm">Share of your activity between {hour(r.lateNight.startHour)} and {hour(r.lateNight.endHour)}.</p>
    <HBars
      bars={r.lateNight.byYear.map((y) => ({ label: String(y.year), value: y.share, highlight: false }))}
      unit="permille"
      label="Late-night share by year"
    />
    <details class="mt-3 text-sm">
      <summary class="text-muted">Show as table</summary>
      <Table
        caption="Late nights by year"
        head={['Year', 'Share', 'Actions counted']}
        rows={r.lateNight.byYear.map((y) => [String(y.year), pct(y.share), num(y.n)])}
        numeric={[1, 2]}
      />
    </details>
  </ChartFrame>

  <ChartFrame title="Longest quiet stretches">
    {#if r.quiet.length === 0}
      <p>No long quiet stretch inside the covered dates.</p>
    {:else}
      <Table
        caption="Longest quiet stretches"
        head={['From', 'To', 'Days']}
        rows={r.quiet.map((q) => [day(q.range.from), day(q.range.to), num(q.days)])}
        numeric={[2]}
      />
    {/if}
  </ChartFrame>

  <ChartFrame title="When the pattern shifted">
    {#if r.shifts.length === 0}
      <p>No lasting shift found in this range.</p>
    {:else}
      <ul class="grid gap-8">
        {#each r.shifts as s, i (i)}
          <li>
            <p class="serif text-lg"><Sentence segs={s.sentence} /></p>
            {#if s.points.length > 1}
              <div class="mt-3"><LineChart points={s.points} unit="permille" label={s.sentence.map((x) => x.v).join('')} /></div>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </ChartFrame>
{/if}
