<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, ApiError } from '../../api/client';
  import type { Agent, AgentSearchResponse } from '../../api/types';
  import { session } from '../../session.svelte';
  import { router } from '../../router.svelte';
  import { onKeys, isMod } from '../../keys';
  import { num, modKey } from '../../format';
  import Button from '../../components/ui/Button.svelte';
  import LabelPill from '../../components/ui/LabelPill.svelte';
  import ErrorState from '../../components/ui/ErrorState.svelte';
  import Icon from '../../components/ui/Icon.svelte';
  import Snippet from '../../components/domain/Snippet.svelte';

  let { agent, onreceipt, queryInput = $bindable(null) }: { agent: Agent; onreceipt: (id: string) => void; queryInput?: HTMLInputElement | null } = $props();

  let query = $state('');
  let phase = $state<'idle' | 'loading' | 'ready' | 'error'>('idle');
  let result = $state<AgentSearchResponse | null>(null);
  let error = $state<ApiError | null>(null);

  async function run() {
    const q = query.trim();
    if (!q || phase === 'loading' || session.writeBlock) return;
    phase = 'loading';
    error = null;
    try {
      result = await unwrap(api.POST('/agents/{agent_id}/query', { params: { path: { agent_id: agent.id } }, body: { query: q, limit: 20 } }));
      phase = 'ready';
    } catch (e) {
      error = e instanceof ApiError ? e : null;
      phase = 'error';
    }
  }

  onMount(() =>
    onKeys((e) => {
      if (isMod(e) && e.key === 'Enter') {
        void run();
        return true;
      }
      return false;
    }),
  );

  const w = $derived(result?.withheld);
  const reasons = $derived(
    w
      ? [
          { n: w.label_blocks_agents, t: 'label blocks agents' },
          { n: w.outside_agent_scope, t: 'outside agent scope' },
          { n: w.owner_lacks_access, t: 'owner lacks access' },
        ].filter((x) => x.n > 0)
      : [],
  );
</script>

{#snippet withheldStrip(r: AgentSearchResponse)}
  {#if r.withheld.total > 0}
    <div class="flex flex-wrap items-center gap-x-2 gap-y-1 rounded-md border border-line bg-sunken px-3 py-2 text-sm">
      <span class="font-semibold text-ink">Withheld</span>
      {#each reasons as x, i (x.t)}
        {#if i > 0}<span aria-hidden="true" class="text-faint">·</span>{/if}
        <button class="text-muted underline-offset-2 hover:text-ink hover:underline" onclick={() => onreceipt(r.receipt_id)}>
          <span class="font-mono text-ink tabular">{num(x.n)}</span> {x.t}
        </button>
      {/each}
    </div>
  {/if}
{/snippet}

<div class="flex flex-col gap-4 p-5">
  <form
    role="search"
    aria-label="Query as {agent.name}"
    class="flex items-end gap-2"
    onsubmit={(e) => {
      e.preventDefault();
      void run();
    }}
  >
    <div class="flex flex-1 flex-col gap-1">
      <label for="agent-query" class="text-xs font-semibold text-muted">Query</label>
      <input
        id="agent-query"
        bind:this={queryInput}
        bind:value={query}
        type="text"
        placeholder="refund policy"
        maxlength="500"
        class="h-control w-full rounded-md border border-line-strong bg-raised px-2.5 text-sm placeholder:text-faint"
      />
    </div>
    <Button type="submit" variant="primary" icon="play" loading={phase === 'loading'} disabledReason={session.writeBlock} kbd="{modKey}↵">Run as {agent.name}</Button>
  </form>

  {#if phase === 'idle'}
    <div class="flex items-start gap-3 rounded-md border border-dashed border-line-strong p-4 text-sm text-muted">
      <Icon name="agents" size={20} />
      <p>Run a query to see what this agent can reach. Results use the same Reach engine as the token API, and every run writes a receipt.</p>
    </div>
  {:else if phase === 'loading'}
    <div aria-hidden="true" class="flex flex-col gap-2">
      {#each [1, 2, 3] as i (i)}
        <div class="flex flex-col gap-2 rounded-md border border-line p-3"><span class="skeleton h-3 w-48 rounded-sm"></span><span class="skeleton h-3 w-full rounded-sm"></span></div>
      {/each}
    </div>
    <span class="sr-only" role="status">Running query</span>
  {:else if phase === 'error'}
    <ErrorState title="Query failed" {error} onretry={run} />
  {:else if result}
    {@const r = result}
    <div class="flex items-center justify-between text-sm">
      <p class="text-ink" role="status"><span class="font-mono tabular">{num(r.returned)}</span> {r.returned === 1 ? 'file' : 'files'} returned for “{r.query}”</p>
      <button class="inline-flex items-center gap-1 font-mono text-sm text-accent-ink hover:underline" onclick={() => onreceipt(r.receipt_id)}>
        <Icon name="receipt" size={14} /> Receipt #{r.receipt_display_id}
      </button>
    </div>
    {@render withheldStrip(r)}
    {#if r.results.length === 0}
      <div class="rounded-md border border-line p-4">
        <p class="font-semibold text-ink">No files matched. {num(r.withheld.total)} {r.withheld.total === 1 ? 'was' : 'were'} withheld</p>
        <p class="mt-1 text-sm text-muted">{reasons.map((x) => `${num(x.n)} ${x.t}`).join(' · ') || 'Nothing matched this query anywhere.'}</p>
      </div>
    {:else}
      <ul role="list" class="flex flex-col gap-2">
        {#each r.results as h (h.id)}
          <li class="rounded-md border border-line bg-raised p-3">
            <div class="flex items-center gap-2">
              <Icon name="file" size={16} class="text-muted" />
              <a href={router.href('/files', { open: h.id })} class="font-semibold text-ink hover:underline">{h.name}</a>
              {#if h.label}<LabelPill label={h.label} />{/if}
              <span class="flex-1"></span>
              {#if h.rank !== undefined}<span class="font-mono text-xs text-muted" title="Rank">{h.rank.toFixed(2)}</span>{/if}
            </div>
            <p class="mt-0.5 font-mono text-xs text-muted">{h.path}</p>
            <p class="mt-1.5 text-sm text-ink"><Snippet parts={h.snippet_parts} /></p>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</div>
