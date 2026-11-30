<script lang="ts">
  import { api, unwrap, reason } from '../lib/api/client';
  import type { Bank, Item, ItemPage } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { router, link } from '../lib/router.svelte';
  import { routeParam } from '.';
  import { toasts } from '../lib/stores/toast.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import Table from '../lib/components/Table.svelte';
  import Button from '../lib/components/Button.svelte';
  import Select from '../lib/components/Select.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import FluencyStars from '../lib/game/FluencyStars.svelte';
  import type { Column, Sort } from '../lib/components/table';
  import { SAMPLE_CSV_URL } from '../lib/game/upload';
  import { DIFFICULTY, savedPips } from '../lib/game/lanes';
  import { int, percent, decimal, dateTime } from '../lib/format';

  type SortKey = 'seq' | 'topic' | 'difficulty' | 'responses' | 'p_correct' | 'fluency';
  type FluencyFilter = 'all' | 'new' | 'learned' | 'fluent' | 'locked';
  let fluencyFilter = $state<FluencyFilter>('all');
  const PAGE = 200;
  const id = $derived(routeParam(router.path, 'id') ?? 0);
  const bank = new Resource<Bank>(() => unwrap(api.GET('/api/banks/{bank_id}', { params: { path: { bank_id: id } } })));
  let topic = $state('');
  let sort = $state<Sort>({ key: 'seq', dir: 'ascending' });
  let items = $state<Item[]>([]);
  let total = $state(0);
  let itemsLoading = $state(true);
  let itemsError = $state<string | null>(null);
  let recalibrating = $state(false);
  let confirmDelete = $state(false);
  let deleting = $state(false);
  let filterEl: HTMLSelectElement | null = null;

  async function loadItems(offset = 0) {
    itemsLoading = true;
    itemsError = null;
    try {
      const page: ItemPage = await unwrap(
        api.GET('/api/banks/{bank_id}/items', {
          params: {
            path: { bank_id: id },
            query: { topic: topic || undefined, sort: (sort?.key ?? 'seq') as SortKey, order: sort?.dir === 'descending' ? 'desc' : 'asc', limit: PAGE, offset },
          },
        }),
      );
      items = offset === 0 ? page.items : [...items, ...page.items];
      total = page.total;
    } catch (e) {
      itemsError = reason(e);
    } finally {
      itemsLoading = false;
    }
  }

  $effect(() => {
    if (id) void bank.load();
  });
  $effect(() => {
    void [id, topic, sort];
    if (id) void loadItems(0);
  });

  const columns: Column<Item>[] = [
    { key: 'topic', label: 'Topic', sortable: true },
    { key: 'stem', label: 'Question' },
    { key: 'difficulty', label: 'Difficulty', sortable: true },
    { key: 'calibrated', label: 'Calibrated' },
    { key: 'responses', label: 'Responses', sortable: true, align: 'right' },
    { key: 'p_correct', label: '% correct', sortable: true, align: 'right' },
    { key: 'fluency', label: 'Fluency', sortable: true },
  ];
  const topics = $derived([{ value: '', label: 'All topics' }, ...(bank.data?.topics ?? []).map((t) => ({ value: t.topic, label: `${t.topic} (${t.count})` }))]);

  async function recalibrate() {
    recalibrating = true;
    try {
      const r = await unwrap(api.POST('/api/banks/{bank_id}/recalibrate', { params: { path: { bank_id: id } } }));
      toasts.success(`Recalibrated: ${r.items_moved} items moved, largest shift ${decimal(r.largest_shift, 1)}.`);
      await Promise.all([bank.load(), loadItems(0)]);
    } catch (e) {
      toasts.error(`Couldn't recalibrate. ${reason(e)}`);
    } finally {
      recalibrating = false;
    }
  }
  async function remove() {
    deleting = true;
    try {
      await unwrap(api.DELETE('/api/banks/{bank_id}', { params: { path: { bank_id: id } } }));
      toasts.success('Bank deleted.');
      confirmDelete = false;
      router.go('/banks');
    } catch (e) {
      toasts.error(`Couldn't delete the bank. ${reason(e)}`);
    } finally {
      deleting = false;
    }
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if (e.key === '/') {
      e.preventDefault();
      filterEl = document.querySelector<HTMLSelectElement>('#topic-filter select, select[data-filter]');
      filterEl?.focus();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-6xl flex-col gap-5 px-6 py-6">
  <a href="/banks" onclick={link} class="self-start text-sm text-ink-2 hover:text-ink">← All banks</a>
  {#if bank.error && !bank.data}
    <h1 class="font-display text-2xl font-semibold">Bank</h1>
    <ErrorState message="Couldn't load this bank. {bank.error}" onretry={() => bank.load()} />
  {:else if !bank.data}
    <div class="flex flex-col gap-2" aria-busy="true"><h1 class="sr-only">Bank</h1><Skeleton width="40%" height={22} /><Skeleton width="25%" /></div>
  {:else}
    {@const b = bank.data}
    <div class="flex flex-wrap items-end justify-between gap-3">
      <div>
        <h1 class="font-display text-2xl font-semibold">{b.name}</h1>
        <p class="mt-1 text-ink-2">
          {int(b.item_count)} questions · {b.topics.length} topics · {b.calibrated_pct}% calibrated · {int(b.response_count)} answers · {int(b.ride_count)} rides
          {#if b.last_calibrated_at}· last calibrated {dateTime(b.last_calibrated_at)}{/if}
        </p>
      </div>
      <div class="flex flex-wrap gap-2">
        <a href="/ride/{b.id}?pips={savedPips()}" onclick={link} class="u-btn u-btn-primary h-8 px-3">Ride</a>
        <a href="/ride/{b.id}?mode=speedrun" onclick={link} class="u-btn u-btn-secondary h-8 px-3">Speedrun</a>
        <Button loading={recalibrating} onclick={recalibrate}>Recalibrate</Button>
        <a href={SAMPLE_CSV_URL} download="gatecrash-sample.csv" class="u-btn u-btn-secondary h-8 px-3">Download sample CSV</a>
        <Button variant="danger" onclick={() => (confirmDelete = true)}>Delete bank</Button>
      </div>
    </div>

    <div class="flex items-end gap-3" id="topic-filter">
      <Select label="Topic (press /)" options={topics} bind:value={topic} data-filter />
      <Segmented label="Fluency" size="sm" bind:value={fluencyFilter} options={[{ value: 'all', label: 'All' }, { value: 'new', label: 'New' }, { value: 'learned', label: 'Learned' }, { value: 'fluent', label: 'Fluent' }, { value: 'locked', label: 'Locked in' }]} />
      <span class="pb-1.5 text-sm text-ink-2">{int(total)} {total === 1 ? 'question' : 'questions'}</span>
    </div>

    {#if itemsError}
      <ErrorState message="Couldn't load the questions. {itemsError}" onretry={() => loadItems(0)} />
    {:else}
      <div class="u-card overflow-x-auto">
        <Table caption="Questions in {b.name}" {columns} rows={fluencyFilter === 'all' ? items : items.filter((i) => i.fluency === fluencyFilter)} key={(i) => i.id} bind:sort manualSort loading={itemsLoading && items.length === 0} empty="No questions match this topic.">
          {#snippet row(i)}
            <td>{i.topic ?? '-'}</td>
            <td class="max-w-[420px]"><div class="truncate" title={i.stem}>{i.stem}</div></td>
            <td class="whitespace-nowrap">{DIFFICULTY[i.difficulty_label]} <span class="num text-ink-2">{decimal(i.difficulty, 2)}</span></td>
            <td>{#if i.calibrated}<Badge tone="ok">Calibrated</Badge>{:else}<Badge>Not yet</Badge>{/if}</td>
            <td class="r num">{i.responses ? int(i.responses) : '-'}</td>
            <td class="r num">{i.p_correct == null ? '-' : percent(i.p_correct)}</td>
            <td><FluencyStars level={i.fluency} /></td>
          {/snippet}
        </Table>
      </div>
      {#if items.length < total}
        <Button class="self-center" loading={itemsLoading} onclick={() => loadItems(items.length)}>Show more ({int(total - items.length)} left)</Button>
      {/if}
    {/if}
  {/if}
</div>

<ConfirmDialog
  open={confirmDelete}
  title="Delete this bank?"
  message="Its rides and results are deleted too."
  confirmLabel="Delete bank"
  danger
  busy={deleting}
  onconfirm={remove}
  oncancel={() => (confirmDelete = false)}
/>
