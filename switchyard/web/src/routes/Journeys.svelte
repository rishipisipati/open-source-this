<script lang="ts">
  // Journeys list: status, version, 7-day results; `n` opens the New journey modal.
  import { onMount } from 'svelte';
  import { ApiError, api, reason, unwrap } from '../lib/api/client';
  import type { JourneyListItem, JourneyStatus } from '../lib/api/types';
  import Badge, { type Tone } from '../lib/components/Badge.svelte';
  import Button from '../lib/components/Button.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Input from '../lib/components/Input.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Table from '../lib/components/Table.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import type { Column, Sort } from '../lib/components/table';
  import { int, relative } from '../lib/format';
  import { starterGraph, toApi } from '../lib/journey/graph';
  import Sparkline from '../lib/journey/Sparkline.svelte';
  import { router } from '../lib/router.svelte';
  import { Resource } from '../lib/stores/resource.svelte';

  const list = new Resource<JourneyListItem[]>(() => unwrap(api.GET('/api/journeys')));
  onMount(() => void list.load());

  const TONE: Record<JourneyStatus, Tone> = { draft: 'neutral', live: 'ok', paused: 'warn' };
  const columns: Column<JourneyListItem>[] = [
    { key: 'name', label: 'Name', sortable: true },
    { key: 'status', label: 'Status', sortable: true },
    { key: 'live_version', label: 'Version', sortable: true, align: 'right' },
    { key: 'entered_7d', label: 'Entered 7d', sortable: true, align: 'right' },
    { key: 'converted_7d', label: 'Converted 7d', sortable: true, align: 'right' },
    { key: 'trend', label: 'Trend' },
    { key: 'updated_at', label: 'Updated', sortable: true },
  ];
  let sort = $state<Sort>({ key: 'name', dir: 'ascending' });
  let q = $state('');
  let search: HTMLInputElement | null = $state(null);
  const rows = $derived((list.data ?? []).filter((j) => j.name.toLowerCase().includes(q.trim().toLowerCase())));

  let creating = $state(false);
  let name = $state('');
  let start = $state<'starter' | 'empty'>('starter');
  let busy = $state(false);
  let nameErr = $state<string | null>(null);

  function openNew(s: 'starter' | 'empty' = 'starter') {
    name = '';
    start = s;
    nameErr = null;
    creating = true;
  }
  async function create() {
    if (!name.trim()) {
      nameErr = 'Give the journey a name.';
      return;
    }
    busy = true;
    try {
      let graph;
      if (start === 'starter') {
        const t = await unwrap(api.GET('/api/templates', { params: { query: { channel: 'email' } } }));
        graph = toApi(starterGraph(t.map((x) => x.id)));
      }
      const j = await unwrap(api.POST('/api/journeys', { body: { name: name.trim(), ...(graph ? { graph } : {}) } }));
      creating = false;
      router.go(`/journeys/${j.id}`);
    } catch (e) {
      nameErr = e instanceof ApiError && e.status === 409 ? 'A journey with this name already exists.' : (e instanceof ApiError ? e.fieldErrors('name')[0] : null) ?? reason(e);
    } finally {
      busy = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if (e.key === 'n') { e.preventDefault(); openNew(); }
    else if (e.key === '/') { e.preventDefault(); search?.focus(); }
  }
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-6xl flex-col gap-4 px-6 py-6">
  <div class="flex items-end gap-3">
    <div class="flex-1">
      <h1 class="text-xl font-[650]">Journeys</h1>
      <p class="mt-1 text-ink-2">Entry rules and steps that move profiles along as events arrive.</p>
    </div>
    <Input label="Search journeys" hideLabel placeholder="Search  /" type="search" bind:value={q} bind:el={search} class="w-56" />
    <Button variant="primary" aria-keyshortcuts="N" onclick={() => openNew()}>New journey <Kbd>N</Kbd></Button>
  </div>

  {#if list.error}
    <ErrorState message="Could not load journeys. Check your connection and try again." onretry={() => list.load()} />
  {:else if list.data && list.data.length === 0}
    <div class="u-card flex flex-col items-center px-6 pt-10">
      <h2 class="text-lg font-semibold">No journeys yet</h2>
      <EmptyState compact message="A journey sends the right message to the right profiles as events arrive. Start from a template graph or an empty canvas.">
        {#snippet action()}
          <div class="flex gap-2">
            <Button variant="primary" onclick={() => openNew('starter')}>Start from a starter graph</Button>
            <Button onclick={() => openNew('empty')}>Empty canvas</Button>
          </div>
        {/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="u-card overflow-hidden">
      <Table
        caption="Journeys"
        {columns}
        {rows}
        key={(r) => r.id}
        bind:sort
        loading={list.loading && !list.data}
        empty={q ? `No journeys match '${q}'.` : 'No journeys yet.'}
        onrowclick={(r) => router.go(`/journeys/${r.id}`)}
      >
        {#snippet row(r)}
          <td class="font-medium">{r.name}</td>
          <td><Badge tone={TONE[r.status]} dot>{r.status}</Badge>{#if r.has_unpublished_changes && r.status !== 'draft'} <span class="text-xs text-ink-3">edited</span>{/if}</td>
          <td class="r num">{r.live_version != null ? `v${r.live_version}` : '–'}</td>
          <td class="r num">{int(r.entered_7d)}</td>
          <td class="r num">{int(r.converted_7d)}</td>
          <td><Sparkline values={r.entered_daily} /></td>
          <td class="num text-ink-2">{relative(r.updated_at)}</td>
        {/snippet}
      </Table>
    </div>
  {/if}
</div>

<Modal open={creating} title="New journey" onclose={() => (creating = false)}>
  <form class="flex flex-col gap-3" onsubmit={(e) => { e.preventDefault(); void create(); }}>
    <Input label="Name" bind:value={name} error={nameErr} placeholder="Cart abandonment" />
    <div class="flex flex-col gap-1">
      <span class="text-xs text-ink-2" id="start-l">Start from</span>
      <Segmented label="Start from" options={[{ value: 'starter', label: 'Starter graph (Welcome series)' }, { value: 'empty', label: 'Empty canvas' }]} bind:value={start} />
    </div>
    <button type="submit" class="hidden" tabindex="-1" aria-hidden="true"></button>
  </form>
  {#snippet footer()}
    <Button onclick={() => (creating = false)}>Cancel</Button>
    <Button variant="primary" loading={busy} onclick={create}>Create</Button>
  {/snippet}
</Modal>
