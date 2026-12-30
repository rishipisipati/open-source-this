<script lang="ts">
  import Drawer from '../components/Drawer.svelte';
  import HBars from '../components/HBars.svelte';
  import LineChart from '../components/LineChart.svelte';
  import Missing from '../components/Missing.svelte';
  import ScreenHead from '../components/ScreenHead.svelte';
  import Table from '../components/Table.svelte';
  import MatchModal from '../overlays/MatchModal.svelte';
  import { engine } from '../lib/engine.svelte';
  import { CHANNEL_LABEL, day, duration, month, num, pct, range } from '../lib/format';
  import type { MatchSuggestion, PersonSummary, ViewModel } from '../lib/protocol';
  import { ui } from '../lib/ui.svelte';
  let { view }: { view: ViewModel } = $props();

  const MIN_REPLIES = 20;
  const p = $derived(view.people.data);
  let tab = $state<'one' | 'groups'>('one');
  type Col = 'name' | 'messages' | 'start' | 'you' | 'them' | 'last';
  let sort = $state<{ col: Col; desc: boolean }>({ col: 'messages', desc: true });
  const key = (x: PersonSummary, c: Col): number | string =>
    c === 'name' ? x.name.toLowerCase()
    : c === 'messages' ? x.messages
    : c === 'start' ? x.initiation.share ?? -1
    : c === 'you' ? x.reply.nYou >= MIN_REPLIES ? x.reply.you ?? Infinity : Infinity
    : c === 'them' ? x.reply.nThem >= MIN_REPLIES ? x.reply.them ?? Infinity : Infinity
    : x.range.to;
  const rows = $derived.by(() => {
    const list = [...(p?.persons ?? [])];
    list.sort((a, b) => {
      const x = key(a, sort.col);
      const y = key(b, sort.col);
      const c = x < y ? -1 : x > y ? 1 : 0;
      return sort.desc ? -c : c;
    });
    return list;
  });
  function by(col: Col) {
    sort = sort.col === col ? { col, desc: !sort.desc } : { col, desc: col === 'messages' || col === 'start' || col === 'last' };
  }
  const ariaSort = (c: Col) => (sort.col === c ? (sort.desc ? 'descending' : 'ascending') : 'none');

  const quieter = $derived(p?.persons.filter((x) => x.status === 'drifted') ?? []);
  const cameBack = $derived(p?.persons.filter((x) => x.status === 'returned') ?? []);
  const ended = $derived(p?.persons.filter((x) => x.status === 'export_ended') ?? []);

  const selected = $derived(p?.persons.find((x) => x.personKey === ui.person) ?? null);
  const matchesFor = (x: PersonSummary) =>
    view.matches.filter((m) => x.memberKeys.includes(m.a) || x.memberKeys.includes(m.b));
  let matching = $state<MatchSuggestion | null>(null);

  let tbody = $state<HTMLTableSectionElement>();
  function rowKeys(e: KeyboardEvent) {
    if (!tbody) return;
    const btns = Array.from(tbody.querySelectorAll<HTMLButtonElement>('button[data-person]'));
    const i = btns.indexOf(document.activeElement as HTMLButtonElement);
    if (i < 0) return;
    const go = (k: number) => {
      e.preventDefault();
      btns[Math.max(0, Math.min(btns.length - 1, k))]?.focus();
    };
    if (e.key === 'ArrowDown' || e.key === 'j') go(i + 1);
    else if (e.key === 'ArrowUp' || e.key === 'k') go(i - 1);
  }
  const reply = (s: number | null, n: number) => (n < MIN_REPLIES || s === null ? null : duration(s));
</script>

<ScreenHead title="People" />

{#if !view.people.available || !p}
  <Missing
    missing={view.people.missing}
    text="No one-to-one chats found. Add a Messenger or Instagram export, the encrypted chats download, or a WhatsApp chat."
  />
{:else}
  <fieldset class="mb-6 flex gap-2" aria-label="Chats">
    <legend class="sr-only">Chats</legend>
    <label class={['seg', (tab === 'one') && 'on']}><input class="sr-only" type="radio" autocomplete="off" name="ptab" value="one" bind:group={tab} />One-to-one</label>
    <label class={['seg', (tab === 'groups') && 'on']}><input class="sr-only" type="radio" autocomplete="off" name="ptab" value="groups" bind:group={tab} />Groups</label>
  </fieldset>

  {#if tab === 'one'}
    {#if p.persons.length === 0}
      <p>No one-to-one chats found. Add a Messenger or Instagram export, the encrypted chats download, or a WhatsApp chat.</p>
    {:else}
      <div class="scroll-region" role="region" aria-label="One-to-one chats" tabindex="-1">
        <table class="data-table">
          <caption class="sr-only">One-to-one chats. Choose a name for details.</caption>
          <thead>
            <tr>
              {#each [['name', 'Name'], ['messages', 'Messages'], ['start', 'You start'], ['you', 'Your reply'], ['them', 'Their reply'], ['last', 'Last message']] as [c, label] (c)}
                <th class={[(c !== 'name') && 'num', (c === 'start' || c === 'you' || c === 'them') && 'wide']} scope="col" aria-sort={ariaSort(c as Col)}>
                  <button type="button" class="font-medium" onclick={() => by(c as Col)}>{label}</button>
                </th>
              {/each}
            </tr>
          </thead>
          <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
          <tbody bind:this={tbody} onkeydown={rowKeys}>
            {#each rows as x (x.personKey)}
              <tr>
                <th scope="row" class="font-normal">
                  <button type="button" class="link text-left" data-person={x.personKey} onclick={() => (ui.person = x.personKey)}><bdi>{x.name}</bdi></button>
                  <span class="block text-xs text-muted">{x.channels.map((c) => CHANNEL_LABEL[c]).join(', ')}</span>
                </th>
                <td class="num">{num(x.messages)}</td>
                <td class="num wide">{pct(x.initiation.share) || '–'}</td>
                <td class="num wide">{#if reply(x.reply.you, x.reply.nYou)}{reply(x.reply.you, x.reply.nYou)}{:else}<span aria-hidden="true">too few</span><span class="sr-only">fewer than 20 replies</span>{/if}</td>
                <td class="num wide">{#if reply(x.reply.them, x.reply.nThem)}{reply(x.reply.them, x.reply.nThem)}{:else}<span aria-hidden="true">too few</span><span class="sr-only">fewer than 20 replies</span>{/if}</td>
                <td class="num">{month(x.range.to)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      {#if p.more > 0}<p class="mt-2 text-sm text-muted">{num(p.more)} more with only a few messages are not listed.</p>{/if}
      <p class="mt-3 text-xs text-muted">
        n&nbsp;=&nbsp;{num(p.stat.n)}. {range(p.stat.range)}. Replies need {MIN_REPLIES} on each side before a median is shown.
        <button type="button" class="link" onclick={() => ui.go('coverage')}>What's in here</button>
      </p>

      <h2 class="serif mt-12 mb-4 text-xl">Changes over time</h2>
      <div class="grid gap-8 lg:grid-cols-2">
        <section>
          <h3 class="mb-2 font-semibold">Quieter lately</h3>
          {#if quieter.length === 0}<p class="text-sm">No one went quiet while the data still covers them.</p>{/if}
          <ul class="grid gap-2">
            {#each quieter as x (x.personKey)}
              <li class="serif text-lg">
                <bdi class="name">{x.name}</bdi>: quieter from {month(x.statusMonth)}, with data to {month(x.coveredUntil)}.
                {#if matchesFor(x).some((m) => m.state === 'suggested')}
                  <span class="block font-sans text-sm">
                    The same name appears on another app.
                    <button type="button" class="link" onclick={() => ui.go('where')}>Check in Where you talk</button>
                  </span>
                {/if}
              </li>
            {/each}
          </ul>
        </section>
        <section>
          <h3 class="mb-2 font-semibold">Came back</h3>
          {#if cameBack.length === 0}<p class="text-sm">No one came back after a long gap.</p>{/if}
          <ul class="grid gap-2">
            {#each cameBack as x (x.personKey)}
              <li class="serif text-lg"><bdi class="name">{x.name}</bdi>: talking again from {month(x.statusMonth)}.</li>
            {/each}
          </ul>
        </section>
      </div>
      {#if ended.length > 0}
        <p class="mt-6 text-sm text-muted">
          {ended.length === 1 ? 'One chat stops' : `${ended.length} chats stop`} where an export ends, so later months are unknown, not quiet:
          {#each ended as x, i (x.personKey)}<bdi>{x.name}</bdi>{i < ended.length - 1 ? ', ' : '.'}{/each}
        </p>
      {/if}
    {/if}
  {:else if p.groups.length === 0}
    <p>No group chats in these files.</p>
  {:else}
    <Table
      caption="Group chats"
      head={['Group', 'App', 'Members', 'Messages', 'Yours', 'Dates']}
      rows={p.groups.map((g) => [g.title, CHANNEL_LABEL[g.channel], num(g.members), num(g.messages), pct(g.yourShare) || '–', range(g.range)])}
      numeric={[2, 3, 4]}
    />
  {/if}
{/if}

{#if selected}
  <Drawer title={selected.name} onclose={() => (ui.person = null)}>
    <p class="mt-1 text-sm text-muted">{selected.channels.map((c) => CHANNEL_LABEL[c]).join(', ')}. {range(selected.range)}.</p>

    {#if selected.closeness.length > 1}
      <h3 class="mt-6 mb-2 font-semibold">Messages per month</h3>
      <LineChart points={selected.closeness} unit="count" label="Messages per month with {selected.name}" />
      <details class="mt-2 text-sm">
        <summary class="text-muted">Show as table</summary>
        <Table caption="Messages per month" head={['Month', 'Messages']} rows={selected.closeness.map((c) => [month(c.month), num(c.value)])} numeric={[1]} />
      </details>
    {/if}

    <h3 class="mt-6 mb-2 font-semibold">Who starts</h3>
    <HBars
      unit="count"
      label="Conversations started: you {selected.initiation.you}, {selected.name} {selected.initiation.them}"
      bars={[
        { label: 'You', value: selected.initiation.you, highlight: true },
        { label: selected.name, value: selected.initiation.them, highlight: false },
      ]}
    />
    <p class="mt-1 text-xs text-muted">{num(selected.initiation.stat.n)} conversations, {range(selected.initiation.stat.range)}.</p>

    <h3 class="mt-6 mb-2 font-semibold">Median reply time</h3>
    {#if selected.reply.nYou >= MIN_REPLIES && selected.reply.nThem >= MIN_REPLIES && selected.reply.you !== null && selected.reply.them !== null}
      <HBars
        unit="seconds"
        label="Median reply: you {duration(selected.reply.you)}, {selected.name} {duration(selected.reply.them)}"
        bars={[
          { label: 'You', value: selected.reply.you, highlight: true },
          { label: selected.name, value: selected.reply.them, highlight: false },
        ]}
      />
    {:else}
      <p class="text-sm">Too few replies for a median (needs {MIN_REPLIES} each way).</p>
    {/if}
    <p class="mt-1 text-xs text-muted">{num(selected.reply.nYou)} of your replies, {num(selected.reply.nThem)} of theirs.</p>

    <dl class="mt-6 grid grid-cols-[7rem_1fr] gap-2 text-sm">
      <dt class="text-muted">Covered to</dt>
      <dd>{day(selected.coveredUntil)}</dd>
      {#each ['initiation', 'reply_time'] as id (id)}
        {const d = $derived(view.definitions.find((x) => x.id === id))}
        {#if d}<dt class="text-muted">{d.title}</dt><dd>{d.text}</dd>{/if}
      {/each}
    </dl>

    {#each matchesFor(selected) as m (m.a + m.b)}
      <div class="mt-6 border-t border-rule pt-4 text-sm">
        {#if m.state === 'confirmed'}
          <p>Linked with <bdi>{m.aName}</bdi> and <bdi>{m.bName}</bdi> across apps.</p>
          <button type="button" class="btn btn-secondary mt-2" onclick={() => engine.setMatch(m.a, m.b, 'clear')}>Undo match</button>
        {:else if m.state === 'suggested'}
          <button type="button" class="link" onclick={() => (matching = m)}>Match with another name</button>
        {/if}
      </div>
    {/each}
  </Drawer>
{/if}
{#if matching}<MatchModal match={matching} onclose={() => (matching = null)} />{/if}

<style>
  .seg {
    display: inline-flex; align-items: center; min-height: 2.5rem; padding: 0 1rem; cursor: pointer;
    border: 1px solid var(--color-control); border-radius: var(--radius-md); font-size: var(--text-sm);
  }
  .seg.on { background: var(--color-ink); color: var(--color-paper); border-color: var(--color-ink); font-weight: 600; }
  .seg:focus-within { outline: 2px solid var(--color-accent); outline-offset: 2px; }
  @media (max-width: 39.99rem) { .wide { display: none; } }
</style>
