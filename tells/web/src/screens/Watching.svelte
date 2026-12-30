<script lang="ts">
  import ChartFrame from '../components/ChartFrame.svelte';
  import HBars from '../components/HBars.svelte';
  import Missing from '../components/Missing.svelte';
  import ScreenHead from '../components/ScreenHead.svelte';
  import Table from '../components/Table.svelte';
  import { day, num, range } from '../lib/format';
  import type { ViewModel } from '../lib/protocol';
  let { view }: { view: ViewModel } = $props();
  const w = $derived(view.watching.data);
  const bars = $derived(
    w
      ? [
          { label: 'Posts viewed', value: w.totals.postsViewed, highlight: true },
          { label: 'Videos watched', value: w.totals.videosWatched, highlight: true },
          { label: 'Ads viewed', value: w.totals.adsViewed, highlight: true },
          { label: 'Liked', value: w.totals.likes, highlight: false },
          { label: 'Commented', value: w.totals.comments, highlight: false },
          { label: 'Posted', value: w.totals.posts, highlight: false },
          { label: 'Messages sent', value: w.totals.messages, highlight: false },
        ]
      : [],
  );
  const lead = $derived(
    w && w.viewsPerAction !== null
      ? `For every ${num(w.viewsPerAction)} things you viewed, you liked, commented, posted or sent 1.`
      : w
        ? 'You viewed things but took no action in this window.'
        : null,
  );
</script>

<ScreenHead title="Watching and taking part" {lead} />

{#if !view.watching.available || !w}
  <Missing
    missing={view.watching.missing}
    text="No view data. An Instagram export includes posts, videos and ads you viewed, often only for recent weeks."
  />
{:else}
  <p class="mb-8 text-sm">View data covers {range(w.window)} only.</p>
  <ChartFrame title="Viewed and done" stat={w.stat}>
    <HBars {bars} unit="count" label={lead ?? 'Viewed and done'} />
    <details class="mt-3 text-sm">
      <summary class="text-muted">Show as table</summary>
      <Table caption="Viewed and done" head={['', 'Count']} rows={bars.map((b) => [b.label, num(b.value)])} numeric={[1]} />
    </details>
  </ChartFrame>
  {#if w.weeks.length > 0}
    <ChartFrame title="Week by week">
      <Table
        caption="Viewed and done, by week"
        captionHidden={true}
        head={['Week of', 'Viewed', 'Did something']}
        rows={w.weeks.map((x) => [day(x.week), num(x.viewed), num(x.engaged)])}
        numeric={[1, 2]}
      />
    </ChartFrame>
  {/if}
{/if}
