<script lang="ts">
  import { api, unwrap, ApiError, isAbort, errorMessage } from '../../api/client';
  import type { Receipt } from '../../api/types';
  import { toasts } from '../../toast.svelte';
  import { dateTime, num } from '../../format';
  import DataTable from '../../components/ui/DataTable.svelte';
  import Skeleton from '../../components/ui/Skeleton.svelte';
  import ErrorState from '../../components/ui/ErrorState.svelte';
  import EmptyState from '../../components/ui/EmptyState.svelte';
  import Button from '../../components/ui/Button.svelte';

  let { agentId, onopen }: { agentId: string | null; onopen: (id: string) => void } = $props();

  let rows = $state<Receipt[]>([]);
  let next = $state<string | null>(null);
  let status = $state<'loading' | 'ready' | 'error'>('loading');
  let error = $state<ApiError | null>(null);
  let more = $state(false);
  let activeKey = $state<string | null>(null);
  let ctrl: AbortController | null = null;

  async function load(append = false) {
    ctrl?.abort();
    const c = new AbortController();
    ctrl = c;
    if (append) more = true;
    else status = 'loading';
    try {
      const page = await unwrap(
        api.GET('/receipts', { params: { query: { limit: 50, ...(agentId ? { agent_id: agentId } : {}), ...(append && next ? { cursor: next } : {}) } }, signal: c.signal }),
      );
      rows = append ? [...rows, ...page.receipts] : page.receipts;
      next = page.next_cursor;
      status = 'ready';
    } catch (e) {
      if (isAbort(e)) return;
      if (append) toasts.error(`Couldn't load more receipts. ${errorMessage(e)}`);
      else {
        error = e instanceof ApiError ? e : null;
        status = 'error';
      }
    } finally {
      more = false;
    }
  }
  $effect(() => {
    void agentId;
    void load();
  });
</script>

{#if status === 'loading'}
  <Skeleton rows={6} cols={[18, 16, 36, 8, 8]} />
{:else if status === 'error'}
  <ErrorState title="Couldn't load receipts" {error} onretry={() => load()} />
{:else if rows.length === 0}
  <EmptyState icon="receipt" title="No receipts yet" body="Every console run and token API query writes a receipt here." />
{:else}
  <DataTable
    {rows}
    label="Receipts"
    getKey={(r) => r.id}
    bind:activeKey
    onopen={(r) => onopen(r.id)}
    columns={[
      { key: 'time', label: 'Time', width: '9rem' },
      { key: 'agent', label: 'Agent', width: '10rem' },
      { key: 'query', label: 'Query' },
      { key: 'returned', label: 'Returned', align: 'right', width: '6rem' },
      { key: 'withheld', label: 'Withheld', align: 'right', width: '6rem' },
    ]}
  >
    {#snippet cell(r, key)}
      {#if key === 'time'}<span class="text-muted">{dateTime(r.created_at)}</span>
      {:else if key === 'agent'}{r.agent.name}
      {:else if key === 'query'}<span class="text-ink">“{r.query}”</span> <span class="font-mono text-2xs text-muted">#{r.display_id} · {r.via}</span>
      {:else if key === 'returned'}{num(r.returned)}
      {:else}<span class={r.withheld.total ? 'text-warn' : 'text-muted'}>{num(r.withheld.total)}</span>{/if}
    {/snippet}
    {#snippet footer()}
      {#if next}<div class="p-3"><Button size="sm" loading={more} onclick={() => load(true)}>Load more</Button></div>{/if}
    {/snippet}
  </DataTable>
{/if}
