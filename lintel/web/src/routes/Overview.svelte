<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, type S } from '../lib/api/client';
  import PageHeader from '../lib/ui/PageHeader.svelte';
  import Skeleton from '../lib/ui/Skeleton.svelte';
  import ErrorPanel from '../lib/ui/ErrorPanel.svelte';
  import Table from '../lib/ui/Table.svelte';
  import OutcomeChip from '../lib/ui/OutcomeChip.svelte';
  import Popover from '../lib/ui/Popover.svelte';
  import Trace from '../lib/ui/Trace.svelte';
  import Button from '../lib/ui/Button.svelte';
  import EmptyState from '../lib/ui/EmptyState.svelte';
  import Icon from '../lib/ui/Icon.svelte';
  import { fmtHour, relTime, isTyping, REASON_TEXT } from '../lib/util';
  import { layers } from '../lib/stores/layers.svelte';

  let ov = $state<S['Overview'] | null>(null);
  let ovErr = $state(false);
  let denials = $state<S['AuditEvent'][] | null>(null);
  let denErr = $state(false);
  let why = $state<{ ev: S['AuditEvent']; anchor: HTMLElement } | null>(null);

  async function loadOverview() {
    ovErr = false;
    ov = null;
    try {
      ov = await unwrap(api.GET('/api/v1/overview'));
    } catch {
      ovErr = true;
    }
  }
  async function loadDenials() {
    denErr = false;
    denials = null;
    try {
      denials = (await unwrap(api.GET('/api/v1/audit-events', { params: { query: { outcome: 'deny', limit: 10 } } }))).items;
    } catch {
      denErr = true;
    }
  }
  function refresh() {
    void loadOverview();
    void loadDenials();
  }
  onMount(refresh);
  function onkey(e: KeyboardEvent) {
    if (e.key === 'r' && !isTyping(e) && !layers.any && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      refresh();
    }
  }

  const tiles = $derived(
    ov
      ? [
          { label: 'People', n: ov.counts.users, href: '/people' },
          { label: 'Groups', n: ov.counts.groups, href: '/groups' },
          { label: 'Apps', n: ov.counts.apps, href: '/apps' },
          { label: 'Policies', n: ov.counts.policies, href: '/policies' },
        ]
      : [],
  );
  const buckets = $derived(ov?.signins_24h ?? []);
  const max = $derived(Math.max(1, ...buckets.map((b) => b.allow + b.mfa + b.deny)));
  const totalSignins = $derived(buckets.reduce((s, b) => s + b.allow + b.mfa + b.deny, 0));
  const H = 160;
  function endHour(iso: string) {
    return fmtHour(new Date(new Date(iso).getTime() + 3600_000).toISOString());
  }
</script>

<svelte:window onkeydown={onkey} />
<PageHeader title="Overview" subtitle="Health at a glance. Press r to refresh." />

<div class="space-y-5 p-6">
  {#if ovErr}
    <ErrorPanel message="Couldn't load the overview. Try again." onretry={loadOverview} />
  {/if}
  <div class="grid grid-cols-2 gap-4 lg:grid-cols-4">
    {#if ov}
      {#each tiles as t (t.label)}
        <a href={t.href} class="card group block p-4 hover:border-border-strong">
          <p class="text-sm text-muted">{t.label}</p>
          <p class="mt-1 font-display text-3xl font-[560] tabular">{t.n}</p>
          <p class="mt-1 inline-flex items-center gap-1 text-xs text-faint group-hover:text-accent">Open {t.label.toLowerCase()} <Icon name="arrow-right" size={12} /></p>
        </a>
      {/each}
    {:else if !ovErr}
      {#each Array(4) as _, i (i)}<div class="card p-4"><Skeleton class="h-4 w-20" /><Skeleton class="mt-3 h-8 w-16" /></div>{/each}
    {/if}
  </div>

  <div class="grid gap-5 lg:grid-cols-3">
    <section aria-labelledby="chart-title" class="card p-4 lg:col-span-2">
      <div class="mb-3 flex flex-wrap items-center gap-3">
        <h2 id="chart-title" class="section-title mr-auto">Sign-ins, last 24 hours</h2>
        <span class="inline-flex items-center gap-1 text-xs text-muted"><span class="inline-block size-2.5 rounded-xs bg-allow"></span>Allow</span>
        <span class="inline-flex items-center gap-1 text-xs text-muted"><span class="inline-block size-2.5 rounded-xs bg-mfa"></span>MFA</span>
        <span class="inline-flex items-center gap-1 text-xs text-muted"><span class="inline-block size-2.5 rounded-xs bg-deny"></span>Deny</span>
      </div>
      {#if !ov && !ovErr}
        <Skeleton class="h-40 w-full" />
      {:else if ov && totalSignins === 0}
        <EmptyState message="No sign-ins in the last 24 hours. Sign-ins through Lintel appear here as they happen." />
      {:else if ov}
        <div role="img" aria-label="Stacked bar chart of sign-ins per hour by outcome, {totalSignins} total" aria-describedby="chart-table" class="flex h-[180px] items-end gap-[3px] border-b border-border pb-px">
          {#each buckets as b (b.hour_start)}
            {@const t = b.allow + b.mfa + b.deny}
            <div class="flex h-full min-w-0 flex-1 flex-col justify-end" title="{fmtHour(b.hour_start)} to {endHour(b.hour_start)}: {b.allow} allowed, {b.mfa} MFA, {b.deny} denied">
              <div class="flex flex-col-reverse overflow-hidden rounded-t-xs" style="height:{(t / max) * H}px">
                <div class="bg-allow" style="height:{t ? (b.allow / t) * 100 : 0}%"></div>
                <div class="bg-mfa" style="height:{t ? (b.mfa / t) * 100 : 0}%"></div>
                <div class="bg-deny" style="height:{t ? (b.deny / t) * 100 : 0}%"></div>
              </div>
            </div>
          {/each}
        </div>
        <div class="mt-1 flex justify-between font-mono text-2xs text-faint" aria-hidden="true">
          <span>{buckets[0] ? fmtHour(buckets[0].hour_start) : ''}</span><span>{buckets.length ? endHour(buckets[buckets.length - 1]!.hour_start) : ''}</span>
        </div>
        <details class="mt-3 text-sm">
          <summary class="cursor-pointer text-muted hover:text-fg">View as table</summary>
          <table id="chart-table" class="mt-2 w-full text-xs">
            <thead><tr class="text-left text-muted"><th class="py-1 font-medium">Hour</th><th class="text-right font-medium">Allowed</th><th class="text-right font-medium">MFA</th><th class="text-right font-medium">Denied</th></tr></thead>
            <tbody>
              {#each buckets as b (b.hour_start)}<tr class="border-t border-border"><td class="py-1">{fmtHour(b.hour_start)} to {endHour(b.hour_start)}</td><td class="tabular text-right">{b.allow}</td><td class="tabular text-right">{b.mfa}</td><td class="tabular text-right">{b.deny}</td></tr>{/each}
            </tbody>
          </table>
        </details>
      {/if}
    </section>

    <section aria-labelledby="draft-title" class="card p-4">
      <h2 id="draft-title" class="section-title mb-3">Pending draft</h2>
      {#if !ov && !ovErr}
        <Skeleton class="h-16 w-full" />
      {:else if ov && ov.pending_drafts.length}
        <ul class="space-y-3">
          {#each ov.pending_drafts as d (d.id)}
            <li class="rounded-md border border-border bg-raised p-3">
              <p class="font-semibold">{d.name}</p>
              <p class="text-sm text-muted">Draft has {d.draft_change_count} {d.draft_change_count === 1 ? 'change' : 'changes'} · based on v{d.published_version}</p>
              <a href="/policies/{d.id}" class="mt-2 inline-flex items-center gap-1 text-sm font-semibold text-accent hover:underline">Open Policy Studio <Icon name="arrow-right" size={12} /></a>
            </li>
          {/each}
        </ul>
      {:else if ov}
        <p class="text-sm text-muted">No pending drafts. Every policy matches its published version.</p>
      {/if}
    </section>
  </div>

  <section aria-labelledby="den-title" class="card overflow-hidden">
    <h2 id="den-title" class="section-title px-4 py-3">Recent denials</h2>
    {#if denErr}
      <div class="p-4"><ErrorPanel message="Couldn't load recent denials. Try again." onretry={loadDenials} /></div>
    {:else if denials && !denials.length}
      <EmptyState message="No denied sign-ins. Nothing has been blocked recently." />
    {:else}
      <Table
        label="Recent denials"
        loading={!denials}
        loadingLabel="Loading recent denials"
        skeletonRows={5}
        rows={denials ?? []}
        rowKey={(r) => r.id}
        columns={[
          { key: 'time', label: 'Time', class: 'w-[16%]' },
          { key: 'person', label: 'Person' },
          { key: 'app', label: 'App' },
          { key: 'rule', label: 'Rule' },
          { key: 'why', label: 'Why', sr: true, class: 'w-[90px]', align: 'right' },
        ]}
      >
        {#snippet cell(r, k)}
          {#if k === 'time'}<span class="text-muted" title={r.occurred_at}>{relTime(r.occurred_at)}</span>
          {:else if k === 'person'}<a class="hover:underline" href="/people?user={r.user.id}">{r.user.display_name}</a>
          {:else if k === 'app'}{r.app.display_name}
          {:else if k === 'rule'}<span class="text-muted">{r.matched_rule_name ?? REASON_TEXT[r.reason]}</span>
          {:else}<Button size="sm" variant="ghost" onclick={(e) => (why = { ev: r, anchor: e.currentTarget as HTMLElement })} aria-label="Why? {r.user.display_name} denied on {r.app.display_name}">Why?</Button>{/if}
        {/snippet}
      </Table>
    {/if}
  </section>
</div>

{#if why}
  {@const ev = why.ev}
  <Popover anchor={why.anchor} label="Why {ev.user.display_name} was denied" width={420} onclose={() => (why = null)}>
    <div class="mb-2 flex items-center gap-2">
      <OutcomeChip outcome={ev.outcome} />
      <span class="text-sm">{ev.user.display_name} · {ev.app.display_name}</span>
    </div>
    <p class="mb-2 text-xs text-muted">{ev.policy.name} v{ev.policy.version} · {ev.context.zone_name ?? 'unknown zone'} · {ev.context.country ?? ''} · {ev.context.platform ?? ''} · {ev.context.risk ?? ''} risk</p>
    <Trace trace={ev.trace} />
  </Popover>
{/if}
