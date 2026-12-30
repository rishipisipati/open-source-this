<script lang="ts">
  import ChartFrame from '../components/ChartFrame.svelte';
  import HBars from '../components/HBars.svelte';
  import Missing from '../components/Missing.svelte';
  import ScreenHead from '../components/ScreenHead.svelte';
  import Table from '../components/Table.svelte';
  import { CHANNEL_LABEL, num, pct } from '../lib/format';
  import type { ViewModel, VoiceRow } from '../lib/protocol';
  let { view }: { view: ViewModel } = $props();
  const v = $derived(view.voice.data);
  const all = $derived(v?.rows.find((r) => r.channel === 'all') ?? null);
  const apps = $derived(v?.rows.filter((r) => r.channel !== 'all') ?? []);
  const label = (r: VoiceRow) => (r.channel === 'all' ? 'All apps' : CHANNEL_LABEL[r.channel]);
  const lead = $derived(all ? `Your typical message is ${num(all.medianLength)} characters.` : null);
</script>

<ScreenHead title="Your voice" {lead}>
  <p class="mt-2 text-sm text-muted">Counted from your messages only.</p>
</ScreenHead>

{#if !view.voice.available || !v || !all}
  <Missing
    missing={view.voice.missing}
    text="None of your own messages are here. Add an export with chats, and check you picked the right name for WhatsApp."
  />
{:else}
  {#if apps.length > 1}
    <ChartFrame title="Length by app" stat={v.stat}>
      <HBars bars={apps.map((r) => ({ label: label(r), value: r.medianLength, highlight: false }))} unit="count" label="Typical message length by app, in characters" />
    </ChartFrame>
  {/if}

  <ChartFrame title="Emoji you use most">
    {#if v.topEmoji.length === 0}
      <p>No emoji has been sent 5 times or more.</p>
    {:else}
      <ol class="flex flex-wrap gap-x-6 gap-y-3">
        {#each v.topEmoji as e (e.token)}
          <li class="flex items-baseline gap-2"><span class="text-2xl">{e.token}</span><span class="tnum text-sm text-muted">{num(e.count)}</span></li>
        {/each}
      </ol>
    {/if}
  </ChartFrame>

  <ChartFrame title="Words you use most">
    {#if v.topWords.length === 0}
      <p>No word has been sent 5 times or more.</p>
    {:else}
      <ol class="words">
        {#each v.topWords as w (w.token)}
          <li class="rule-b flex justify-between gap-4 py-1.5"><bdi>{w.token}</bdi><span class="tnum text-muted">{num(w.count)}</span></li>
        {/each}
      </ol>
      <p class="mt-2 text-xs text-muted">Only words you sent 5 times or more appear here.</p>
    {/if}
  </ChartFrame>

  <ChartFrame title="Questions and several in a row">
    <p class="serif text-lg">{pct(all.questionShare)} of your messages end with a question mark.</p>
    <p class="serif mt-2 text-lg">You send two or more messages before a reply in {pct(all.doubleTextShare)} of turns.</p>
    <div class="mt-4">
      <Table
        caption="Your messages by app"
        head={['App', 'Messages', 'Typical length', 'With emoji', 'Questions', 'Several in a row']}
        rows={v.rows.map((r) => [label(r), num(r.messages), num(r.medianLength), pct(r.emojiShare), pct(r.questionShare), pct(r.doubleTextShare)])}
        numeric={[1, 2, 3, 4, 5]}
      />
    </div>
  </ChartFrame>
{/if}

<style>
  .words { columns: 2; column-gap: 2.5rem; max-width: 36rem; }
  .words li { break-inside: avoid; }
  @media (max-width: 39.99rem) { .words { columns: 1; } }
</style>
