<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api, unwrap } from '../../api/client';
  import type { Agent } from '../../api/types';
  import { Resource } from '../../resource.svelte';
  import { router } from '../../router.svelte';
  import { session } from '../../session.svelte';
  import { toasts } from '../../toast.svelte';
  import { onKeys } from '../../keys';
  import { num } from '../../format';
  import Tabs from '../../components/ui/Tabs.svelte';
  import Button from '../../components/ui/Button.svelte';
  import EmptyState from '../../components/ui/EmptyState.svelte';
  import ErrorState from '../../components/ui/ErrorState.svelte';
  import PrincipalGlyph from '../../components/ui/PrincipalGlyph.svelte';
  import Console from './Console.svelte';
  import Receipts from './Receipts.svelte';
  import TokenApi from './TokenApi.svelte';
  import ReceiptDrawer from './ReceiptDrawer.svelte';
  import CreateAgentModal from './CreateAgentModal.svelte';

  const agents = new Resource<Agent[]>();
  const load = (quiet = false) => agents.load(async (signal) => (await unwrap(api.GET('/agents', { signal }))).agents, { quiet });
  onMount(() => {
    void load();
  });

  const selectedId = $derived(router.get('a') ?? agents.data?.[0]?.id ?? null);
  const agent = $derived(agents.data?.find((a) => a.id === selectedId) ?? null);
  let tab = $state(router.get('tab') ?? 'console');
  $effect(() => {
    const want = tab === 'console' ? null : tab;
    if (untrack(() => router.get('tab')) !== want) router.setQuery({ tab: want });
  });
  let creating = $state(false);
  let receiptId = $state<string | null>(null);
  let queryInput: HTMLInputElement | null = $state(null);
  const listEls: Record<string, HTMLElement | null> = $state({});

  function select(a: Agent) {
    router.setQuery({ a: a.id });
  }

  onMount(() =>
    onKeys((e) => {
      if (e.metaKey || e.ctrlKey || e.altKey || creating) return false;
      if (e.key === 'n') {
        if (session.writeBlock) toasts.error(session.writeBlock);
        else creating = true;
        return true;
      }
      if (e.key === '/' && agent) {
        tab = 'console';
        queueMicrotask(() => queryInput?.focus());
        return true;
      }
      return false;
    }),
  );

  function listKey(e: KeyboardEvent, i: number) {
    const list = agents.data ?? [];
    const d = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const n = list[Math.max(0, Math.min(list.length - 1, i + d))];
    if (n) {
      select(n);
      listEls[n.id]?.focus();
    }
  }
</script>

<div class="flex h-full">
  <aside class="flex w-70 shrink-0 flex-col border-r border-line bg-surface" aria-label="Agents list">
    <div class="flex h-12 items-center justify-between border-b border-line px-3">
      <h2 class="text-sm font-semibold text-ink">Agents{#if agents.data}<span class="ml-1.5 font-mono text-xs text-muted">{agents.data.length}</span>{/if}</h2>
      <Button size="sm" variant="primary" icon="plus" disabledReason={session.writeBlock} onclick={() => (creating = true)} kbd="n">New agent</Button>
    </div>
    <div class="min-h-0 flex-1 overflow-y-auto">
      {#if agents.status === 'loading' || agents.status === 'idle'}
        <div class="flex flex-col gap-4 p-3" aria-hidden="true">
          {#each [1, 2, 3] as i (i)}<div class="flex flex-col gap-2"><span class="skeleton h-4 w-36 rounded-sm"></span><span class="skeleton h-3 w-48 rounded-sm"></span></div>{/each}
        </div>
      {:else if agents.status === 'error'}
        <ErrorState title="Couldn't load agents" error={agents.error} onretry={() => load()} />
      {:else if agents.data?.length}
        <ul role="listbox" aria-label="Agents" class="flex flex-col p-2">
          {#each agents.data as a, i (a.id)}
            {@const sel = a.id === selectedId}
            <li
              bind:this={listEls[a.id]}
              role="option"
              aria-selected={sel}
              tabindex={sel ? 0 : -1}
              class="relative flex cursor-pointer flex-col gap-1 rounded-md px-3 py-2.5 {sel ? 'bg-accent-soft' : 'hover:bg-sunken'}"
              onclick={() => select(a)}
              onkeydown={(e) => listKey(e, i)}
            >
              {#if sel}<span class="absolute inset-y-2 left-0 w-0.5 rounded-pill bg-accent" aria-hidden="true"></span>{/if}
              <span class="flex items-center gap-2">
                <PrincipalGlyph kind="agent" name={a.name} />
                <span class="flex-1 truncate font-semibold text-ink">{a.name}</span>
                <span class="font-mono text-xs text-muted tabular" title="Queries in the last 7 days">{num(a.queries_7d)}<span class="sr-only"> queries in 7 days</span></span>
              </span>
              <span class="pl-7 text-xs text-muted">Owner {a.owner.name}</span>
              <span class="flex flex-wrap gap-1 pl-7">
                {#each a.scope as s (s.id)}<span class="rounded-sm border border-line bg-raised px-1.5 font-mono text-2xs text-muted">{s.path}</span>{/each}
              </span>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </aside>

  <section class="flex min-w-0 flex-1 flex-col bg-surface" aria-label="Agent detail">
    {#if agents.status === 'ready' && !agents.data?.length}
      <EmptyState icon="agents" title="No agents yet" body="An agent is an identity with an owner and a folder scope. Create one to test what an AI client could see.">
        {#snippet action()}<Button variant="primary" icon="plus" disabledReason={session.writeBlock} onclick={() => (creating = true)}>Create agent</Button>{/snippet}
      </EmptyState>
    {:else if agent}
      <div class="flex h-12 shrink-0 items-center gap-3 px-5">
        <h2 class="font-display text-lg font-semibold text-ink">{agent.name}</h2>
        <span class="text-sm text-muted">owned by {agent.owner.name} · token <code class="font-mono">{agent.token_prefix}…</code></span>
      </div>
      <Tabs
        tabs={[
          { id: 'console', label: 'Console' },
          { id: 'receipts', label: 'Receipts' },
          { id: 'token', label: 'Token API' },
        ]}
        bind:active={tab}
        label="Agent tools"
      >
        {#snippet panel(id)}
          {#if id === 'console'}
            {#key agent.id}<Console {agent} bind:queryInput onreceipt={(rid) => (receiptId = rid)} />{/key}
          {:else if id === 'receipts'}
            <Receipts agentId={agent.id} onopen={(rid) => (receiptId = rid)} />
          {:else}
            <TokenApi {agent} />
          {/if}
        {/snippet}
      </Tabs>
    {/if}
  </section>
</div>

{#if receiptId}<ReceiptDrawer {receiptId} onclose={() => (receiptId = null)} />{/if}
{#if creating}
  <CreateAgentModal
    onclose={() => (creating = false)}
    oncreated={(a) => {
      toasts.show(`Created agent ${a.name}`);
      void load(true).then(() => select(a));
    }}
  />
{/if}
