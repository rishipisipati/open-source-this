<script lang="ts">
  // PLACEHOLDER screen from the starter template: FRONTEND replaces it with the first real
  // screen. It doubles as a live gallery of the shared components (axe-tested in light + dark).
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Select from '../lib/components/Select.svelte';
  import Table from '../lib/components/Table.svelte';
  import Drawer from '../lib/components/Drawer.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import Tabs from '../lib/components/Tabs.svelte';
  import Badge, { type Tone } from '../lib/components/Badge.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import type { Column, Sort } from '../lib/components/table';
  import { toasts } from '../lib/stores/toast.svelte';
  import { session } from '../lib/stores/session.svelte';
  import { int, money, dateTime } from '../lib/format';

  type Sample = { id: number; name: string; count: number; amount_cents: number; state: 'active' | 'paused' | 'failed'; updated_at: string };
  const TONE: Record<Sample['state'], Tone> = { active: 'ok', paused: 'warn', failed: 'danger' };
  const rows: Sample[] = [
    { id: 1, name: 'Alpha', count: 12, amount_cents: 123450, state: 'active', updated_at: '2026-11-23T06:00:00Z' },
    { id: 2, name: 'Bravo', count: 3, amount_cents: 9900, state: 'paused', updated_at: '2026-11-22T14:30:00Z' },
    { id: 3, name: 'Charlie', count: 40, amount_cents: 500, state: 'failed', updated_at: '2026-11-21T09:15:00Z' },
  ];
  const columns: Column<Sample>[] = [
    { key: 'name', label: 'Name', sortable: true },
    { key: 'state', label: 'State' },
    { key: 'count', label: 'Count', sortable: true, align: 'right' },
    { key: 'amount_cents', label: 'Amount', sortable: true, align: 'right' },
    { key: 'updated_at', label: 'Updated', sortable: true },
  ];

  let tab = $state<'table' | 'form' | 'states'>('table');
  let sort = $state<Sort>({ key: 'name', dir: 'ascending' });
  let open = $state<Sample | null>(null);
  let confirming = $state(false);
  let name = $state('');
  let kind = $state('a');
</script>

<div class="flex flex-col gap-4 px-6 py-6">
  <div>
    <h1 class="text-xl font-[650]">Home</h1>
    <p class="mt-1 text-ink-2">Signed in as {session.user?.email}. This placeholder screen lists the shared components; replace it.</p>
  </div>

  <Tabs label="Component gallery" idPrefix="home" bind:value={tab} tabs={[{ value: 'table', label: 'Table', count: rows.length }, { value: 'form', label: 'Form' }, { value: 'states', label: 'States' }]} />

    <div id="home-panel-table" role="tabpanel" aria-labelledby="home-tab-table" hidden={tab !== 'table'} class="u-card overflow-hidden">
      <Table caption="Sample rows" {columns} {rows} key={(r) => r.id} bind:sort onrowclick={(r) => (open = r)} selected={open?.id}>
        {#snippet row(r)}
          <td class="font-medium">{r.name}</td>
          <td><Badge tone={TONE[r.state]} dot>{r.state}</Badge></td>
          <td class="r num">{int(r.count)}</td>
          <td class="r num">{money(r.amount_cents)}</td>
          <td class="num">{dateTime(r.updated_at)}</td>
        {/snippet}
      </Table>
    </div>
    <div id="home-panel-form" role="tabpanel" aria-labelledby="home-tab-form" hidden={tab !== 'form'} class="u-card flex max-w-md flex-col gap-3 p-4">
      <Input label="Name" bind:value={name} helper="Shown in toasts." />
      <Select label="Kind" bind:value={kind} options={[{ value: 'a', label: 'Kind A' }, { value: 'b', label: 'Kind B' }]} />
      <div class="flex gap-2">
        <Button variant="primary" onclick={() => toasts.success(`Saved ${name || 'nothing'}`)}>Save</Button>
        <Button variant="danger" onclick={() => (confirming = true)}>Delete</Button>
        <Button variant="ghost" onclick={() => toasts.error('Something failed. Try again.')}>Fail</Button>
      </div>
      <p class="text-xs text-ink-3">Press <Kbd>g</Kbd> then <Kbd>h</Kbd> to come home, <Kbd>t</Kbd> to cycle the theme.</p>
    </div>
    <div id="home-panel-states" role="tabpanel" aria-labelledby="home-tab-states" hidden={tab !== 'states'} class="u-card flex flex-col gap-3 p-4">
      <EmptyState compact message="Nothing here yet." />
      <ErrorState compact message="Couldn't load the list. Check your connection." onretry={() => toasts.info('Retrying')} />
      <div class="flex flex-col gap-2" aria-hidden="true"><Skeleton width="60%" /><Skeleton width="40%" /></div>
      <div class="flex gap-2"><Badge>neutral</Badge><Badge tone="accent">accent</Badge><Badge tone="ok">ok</Badge><Badge tone="warn">warn</Badge><Badge tone="danger">danger</Badge></div>
    </div>
</div>

<Drawer open={open != null} title={open?.name ?? ''} onclose={() => (open = null)}>
  {#if open}
    <dl class="grid grid-cols-[auto_1fr] gap-x-4 gap-y-2">
      <dt class="text-ink-3">Count</dt><dd class="num">{int(open.count)}</dd>
      <dt class="text-ink-3">Amount</dt><dd class="num">{money(open.amount_cents)}</dd>
      <dt class="text-ink-3">Updated</dt><dd class="num">{dateTime(open.updated_at)}</dd>
    </dl>
  {/if}
  {#snippet footer()}<Button onclick={() => (open = null)}>Close</Button>{/snippet}
</Drawer>

<ConfirmDialog
  open={confirming}
  title="Delete sample?"
  message="This cannot be undone."
  confirmLabel="Delete"
  danger
  onconfirm={() => {
    confirming = false;
    toasts.success('Deleted');
  }}
  oncancel={() => (confirming = false)}
/>
