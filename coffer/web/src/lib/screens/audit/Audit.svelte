<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, ApiError, isAbort, errorMessage } from '../../api/client';
  import type { AuditAction, AuditEvent, Principal } from '../../api/types';
  import { toasts } from '../../toast.svelte';
  import { onKeys } from '../../keys';
  import { pushLayer } from '../../layers';
  import { dateTime, num, principalKind } from '../../format';
  import DataTable from '../../components/ui/DataTable.svelte';
  import Drawer from '../../components/ui/Drawer.svelte';
  import Button from '../../components/ui/Button.svelte';
  import Skeleton from '../../components/ui/Skeleton.svelte';
  import ErrorState from '../../components/ui/ErrorState.svelte';
  import EmptyState from '../../components/ui/EmptyState.svelte';
  import JsonView from '../../components/ui/JsonView.svelte';
  import PrincipalChip from '../../components/ui/PrincipalChip.svelte';
  import Icon from '../../components/ui/Icon.svelte';
  import PrincipalPicker from '../../components/domain/PrincipalPicker.svelte';

  const ACTIONS: AuditAction[] = [
    'auth.login', 'auth.login_failed', 'auth.logout', 'item.upload', 'item.create_folder', 'item.rename', 'item.trash', 'item.download',
    'grant.create', 'grant.update', 'grant.delete', 'label.set', 'label.clear', 'label_rule.update', 'link.create', 'link.revoke',
    'access.blocked', 'agent.create', 'agent.query', 'source.scan',
  ];

  let actions = $state<AuditAction[]>([]);
  let actor = $state<Principal | null>(null);
  let from = $state('');
  let to = $state('');
  let preset = $state<'24h' | '7d' | '30d' | null>(null);
  let actionsOpen = $state(false);
  let actionsBtn: HTMLButtonElement | null = $state(null);
  let popLayer: (() => void) | null = null;

  let rows = $state<AuditEvent[]>([]);
  let next = $state<string | null>(null);
  let total = $state(0);
  let lowerBound = $state(false);
  let status = $state<'loading' | 'ready' | 'error'>('loading');
  let error = $state<ApiError | null>(null);
  let more = $state(false);
  let activeKey = $state<string | null>(null);
  let detail = $state<AuditEvent | null>(null);
  let ctrl: AbortController | null = null;

  const filtered = $derived(actions.length > 0 || !!actor || !!from || !!to || !!preset);

  function range(): { from?: string; to?: string } {
    if (preset) {
      const h = { '24h': 24, '7d': 24 * 7, '30d': 24 * 30 }[preset];
      return { from: new Date(Date.now() - h * 3600_000).toISOString() };
    }
    const r: { from?: string; to?: string } = {};
    if (from) r.from = new Date(`${from}T00:00:00`).toISOString();
    if (to) {
      const d = new Date(`${to}T00:00:00`);
      d.setDate(d.getDate() + 1);
      r.to = d.toISOString();
    }
    return r;
  }

  async function load(append = false) {
    ctrl?.abort();
    const c = new AbortController();
    ctrl = c;
    if (append) more = true;
    else status = 'loading';
    try {
      const page = await unwrap(
        api.GET('/audit', {
          params: {
            query: {
              limit: 100,
              ...(actions.length ? { action: actions } : {}),
              ...(actor ? { actor_id: actor.id } : {}),
              ...range(),
              ...(append && next ? { cursor: next } : {}),
            },
          },
          signal: c.signal,
        }),
      );
      rows = append ? [...rows, ...page.events] : page.events;
      next = page.next_cursor;
      total = page.total;
      lowerBound = page.total_is_lower_bound;
      status = 'ready';
    } catch (e) {
      if (isAbort(e)) return;
      if (append) toasts.error(`Couldn't load more events. ${errorMessage(e)}`);
      else {
        error = e instanceof ApiError ? e : null;
        status = 'error';
      }
    } finally {
      more = false;
    }
  }
  onMount(() => {
    void load();
  });

  function toggleAction(a: AuditAction) {
    actions = actions.includes(a) ? actions.filter((x) => x !== a) : [...actions, a];
    void load();
  }
  function setActionsOpen(v: boolean) {
    actionsOpen = v;
    if (v) popLayer = pushLayer(() => {
      setActionsOpen(false);
      actionsBtn?.focus();
    });
    else {
      popLayer?.();
      popLayer = null;
    }
  }
  function clearFilters() {
    actions = [];
    actor = null;
    from = '';
    to = '';
    preset = null;
    void load();
  }

  onMount(() =>
    onKeys((e) => {
      if (e.key === 'f' && !e.metaKey && !e.ctrlKey && !e.altKey) {
        actionsBtn?.focus();
        return true;
      }
      return false;
    }),
  );

  const sevTone: Record<AuditEvent['severity'], string> = {
    normal: 'bg-sunken text-ink border-line',
    warn: 'bg-warn-soft text-warn border-transparent',
    danger: 'bg-danger-soft text-danger border-transparent',
  };
</script>

<div class="flex h-full flex-col bg-surface {detail ? 'pr-(--size-drawer)' : ''}">
  <div role="search" aria-label="Filter audit events" class="flex shrink-0 flex-wrap items-end gap-3 border-b border-line px-4 py-3">
    <div class="relative flex flex-col gap-1">
      <span class="text-xs font-semibold text-muted" id="act-label">Action</span>
      <button
        bind:this={actionsBtn}
        class="flex h-control w-52 items-center justify-between gap-2 rounded-md border border-line-strong bg-raised px-2.5 text-sm"
        aria-haspopup="true"
        aria-expanded={actionsOpen}
        aria-labelledby="act-label act-value"
        onclick={() => setActionsOpen(!actionsOpen)}
      >
        <span id="act-value" class="truncate">{actions.length === 0 ? 'All actions' : actions.length === 1 ? actions[0] : `${actions.length} actions`}</span>
        <Icon name="chevron-down" size={14} class="text-muted" />
      </button>
      {#if actionsOpen}
        <div
          class="fade-in absolute top-full left-0 z-40 mt-1 max-h-80 w-64 overflow-y-auto rounded-md border border-line bg-raised p-1 shadow-pop"
          role="group"
          aria-label="Actions"
          onfocusout={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget as Node) && e.relatedTarget !== actionsBtn) setActionsOpen(false);
          }}
        >
          {#each ACTIONS as a (a)}
            <label class="flex h-7 cursor-pointer items-center gap-2 rounded-sm px-2 font-mono text-xs hover:bg-sunken">
              <input type="checkbox" class="accent-(--c-accent)" checked={actions.includes(a)} onchange={() => toggleAction(a)} />{a}
            </label>
          {/each}
        </div>
      {/if}
    </div>
    <div class="flex w-60 flex-col gap-1">
      {#if actor}
        <span class="text-xs font-semibold text-muted">Actor</span>
        <span class="flex h-control items-center gap-1">
          <PrincipalChip kind={principalKind(actor)} name={actor.name} selected class="cursor-default" />
          <Button size="sm" variant="ghost" icon="x" label="Clear actor" onclick={() => { actor = null; void load(); }} />
        </span>
      {:else}
        <PrincipalPicker label="Actor" placeholder="Anyone" kinds={['person', 'guest', 'agent']} onpick={(p) => { actor = p; void load(); }} />
      {/if}
    </div>
    <div class="flex flex-col gap-1">
      <label for="aud-from" class="text-xs font-semibold text-muted">From</label>
      <input id="aud-from" type="date" bind:value={from} onchange={() => { preset = null; void load(); }} class="h-control rounded-md border border-line-strong bg-raised px-2 text-sm" />
    </div>
    <div class="flex flex-col gap-1">
      <label for="aud-to" class="text-xs font-semibold text-muted">To</label>
      <input id="aud-to" type="date" bind:value={to} onchange={() => { preset = null; void load(); }} class="h-control rounded-md border border-line-strong bg-raised px-2 text-sm" />
    </div>
    <div class="flex h-control items-center gap-1" role="group" aria-label="Date presets">
      {#each ['24h', '7d', '30d'] as const as p (p)}
        <button
          class="h-7 rounded-md border px-2 font-mono text-xs {preset === p ? 'border-accent bg-accent-soft text-accent-ink' : 'border-line-strong bg-raised text-ink hover:bg-sunken'}"
          aria-pressed={preset === p}
          onclick={() => {
            preset = preset === p ? null : p;
            from = '';
            to = '';
            void load();
          }}>{p}</button
        >
      {/each}
    </div>
    {#if filtered}<Button variant="ghost" onclick={clearFilters}>Clear filters</Button>{/if}
    <span class="flex-1"></span>
    <p class="text-xs text-muted" aria-live="polite">
      {#if status === 'ready'}Showing {num(rows.length)} of {num(total)}{lowerBound ? '+' : ''}{/if}
    </p>
  </div>

  <div class="min-h-0 flex-1 overflow-auto">
    {#if status === 'loading'}
      <div class="h-7 border-b border-line bg-sunken"></div>
      <Skeleton rows={10} cols={[12, 14, 12, 20, 34]} />
    {:else if status === 'error'}
      <ErrorState title="Couldn't load the audit log" {error} onretry={() => load()} />
    {:else if rows.length === 0}
      {#if filtered}
        <EmptyState icon="filter" title="No events match" body="No events match these filters.">
          {#snippet action()}<Button variant="primary" onclick={clearFilters}>Clear filters</Button>{/snippet}
        </EmptyState>
      {:else}
        <EmptyState icon="audit" title="No activity yet" body="Shares, label changes and downloads are recorded here." />
      {/if}
    {:else}
      <DataTable
        {rows}
        label="Audit events"
        getKey={(r) => r.id}
        bind:activeKey
        onopen={(r) => (detail = r)}
        columns={[
          { key: 'time', label: 'Time', width: '9rem' },
          { key: 'actor', label: 'Actor', width: '11rem' },
          { key: 'action', label: 'Action', width: '11rem' },
          { key: 'target', label: 'Target', width: '16rem' },
          { key: 'summary', label: 'Detail' },
        ]}
      >
        {#snippet cell(r, key)}
          {#if key === 'time'}<span class="font-mono text-xs text-muted tabular">{dateTime(r.occurred_at)}</span>
          {:else if key === 'actor'}{r.actor?.name ?? 'System'}
          {:else if key === 'action'}<span class="inline-flex h-5 items-center rounded-sm border px-1.5 font-mono text-2xs {sevTone[r.severity]}">{r.action}</span>
          {:else if key === 'target'}<span class="font-mono text-xs" title={r.target_display}>{r.target_display}</span>
          {:else}<span class={r.severity === 'danger' ? 'text-danger' : r.severity === 'warn' ? 'text-warn' : 'text-ink'}>{r.summary}</span>{/if}
        {/snippet}
        {#snippet footer()}
          {#if next}
            <div class="flex items-center gap-3 p-3 text-xs text-muted">
              <Button size="sm" loading={more} onclick={() => load(true)}>Load more</Button>
              <span>Showing {num(rows.length)} of {num(total)}{lowerBound ? '+' : ''}</span>
            </div>
          {/if}
        {/snippet}
      </DataTable>
    {/if}
  </div>
</div>

{#if detail}
  {@const d = detail}
  <Drawer title={d.summary} subtitle={d.target_display} onclose={() => (detail = null)}>
    <div class="flex flex-col gap-4 p-4">
      <dl class="grid grid-cols-[6.5rem_1fr] gap-y-1.5 text-sm">
        <dt class="text-muted">Time</dt><dd class="font-mono text-xs">{d.occurred_at}</dd>
        <dt class="text-muted">Actor</dt><dd>{d.actor?.name ?? 'System'}</dd>
        <dt class="text-muted">Action</dt><dd><span class="inline-flex h-5 items-center rounded-sm border px-1.5 font-mono text-2xs {sevTone[d.severity]}">{d.action}</span></dd>
        <dt class="text-muted">Target</dt><dd class="font-mono text-xs">{d.target_kind} · {d.target_display}</dd>
        {#if d.target_id}<dt class="text-muted">Target id</dt><dd class="truncate font-mono text-xs" title={d.target_id}>{d.target_id}</dd>{/if}
        <dt class="text-muted">Event id</dt><dd class="truncate font-mono text-xs" title={d.id}>{d.id}</dd>
      </dl>
      <section aria-labelledby="ev-detail">
        <h3 id="ev-detail" class="mb-2 text-xs font-semibold text-muted">Detail</h3>
        <div class="rounded-md border border-line bg-surface p-3"><JsonView value={d.detail} /></div>
      </section>
    </div>
  </Drawer>
{/if}
