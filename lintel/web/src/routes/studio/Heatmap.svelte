<script lang="ts">
  import { tick } from 'svelte';
  import type { S } from '../../lib/api/client';
  import { api } from '../../lib/api/client';
  import type { Studio } from './studio.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Switch from '../../lib/ui/Switch.svelte';
  import Popover from '../../lib/ui/Popover.svelte';
  import EmptyState from '../../lib/ui/EmptyState.svelte';
  import ErrorPanel from '../../lib/ui/ErrorPanel.svelte';
  import { refs } from '../../lib/stores/refs.svelte';
  import { platformLabel, cap } from '../../lib/util';

  let { studio, ontrace }: { studio: Studio; ontrace: (userId: string, name: string, appId: string) => void } = $props();

  type Cell = S['ImpactResponse']['groups'][number]['cells'][number];
  type Row =
    | { kind: 'group'; id: string; name: string; count: number; cells: Cell[] }
    | { kind: 'user'; id: string; groupId: string; name: string; cells: S['ImpactResponse']['expanded'][number]['users'][number]['cells'] };

  const imp = $derived(studio.impact);
  const rows = $derived.by((): Row[] => {
    if (!imp) return [];
    const out: Row[] = [];
    for (const g of imp.groups) {
      out.push({ kind: 'group', id: g.id, name: g.name, count: g.member_count, cells: g.cells });
      if (studio.expanded.includes(g.id)) {
        const ex = imp.expanded.find((e) => e.group_id === g.id);
        for (const u of ex?.users ?? []) out.push({ kind: 'user', id: u.user_id, groupId: g.id, name: u.display_name, cells: u.cells });
      }
    }
    return out;
  });

  let pos = $state({ r: 0, c: 0 });
  let gridEl: HTMLElement | undefined = $state();
  let pop = $state<{ row: Extract<Row, { kind: 'group' }>; cell: Cell; app: S['Ref']; anchor: HTMLElement } | null>(null);

  const GLYPH = { allow: 'check', mfa: 'mfa', deny: 'deny' } as const;
  const FILL = { allow: 'bg-allow-bg text-allow', mfa: 'bg-mfa-bg text-mfa', deny: 'bg-deny-bg text-deny' } as const;
  const total = (c: S['OutcomeCounts']) => c.allow + c.mfa + c.deny;

  function countsText(c: S['OutcomeCounts']) {
    const parts = [];
    if (c.allow) parts.push(`${c.allow} allow`);
    if (c.mfa) parts.push(`${c.mfa} MFA`);
    if (c.deny) parts.push(`${c.deny} deny`);
    return parts.join(', ') || 'no members';
  }
  function groupLabel(row: Extract<Row, { kind: 'group' }>, cell: Cell, app: string) {
    let s = `${row.name}, ${app}: ${countsText(cell.counts)}`;
    if (cell.changed) s += ` (was ${countsText(cell.published_counts)}). ${cell.changed} changed`;
    if (cell.not_assigned) s += `. ${cell.not_assigned} not assigned`;
    return s;
  }
  function allNotAssigned(row: Extract<Row, { kind: 'group' }>, cell: Cell) {
    return cell.not_assigned > 0 && cell.not_assigned >= total(cell.counts) && row.count > 0;
  }
  async function focusCell(r: number, c: number) {
    const nr = Math.max(0, Math.min(rows.length - 1, r));
    const nc = Math.max(0, Math.min((imp?.apps.length ?? 1) - 1, c));
    pos = { r: nr, c: nc };
    await tick();
    gridEl?.querySelector<HTMLElement>(`[data-cell="${nr}-${nc}"]`)?.focus();
  }
  function cellKey(e: KeyboardEvent, r: number, c: number) {
    const map: Record<string, [number, number]> = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] };
    const m = map[e.key];
    if (m) {
      e.preventDefault();
      void focusCell(r + m[0], c + m[1]);
    } else if (e.key === 'Home') {
      e.preventDefault();
      void focusCell(r, 0);
    } else if (e.key === 'End') {
      e.preventDefault();
      void focusCell(r, 999);
    }
  }
  function openCell(row: Row, ci: number, anchor: HTMLElement) {
    const app = imp?.apps[ci];
    if (!app) return;
    if (row.kind === 'user') {
      ontrace(row.id, row.name, app.id);
      return;
    }
    pop = { row, cell: row.cells[ci]!, app, anchor };
  }
  async function traceSample() {
    if (!pop) return;
    const { row, app, cell } = pop;
    pop = null;
    const ex = imp?.expanded.find((e) => e.group_id === row.id);
    const u = ex?.users.find((x) => x.cells.find((c) => c.app_id === app.id)?.changed) ?? (cell.changed ? undefined : ex?.users[0]);
    if (u) return ontrace(u.user_id, u.display_name, app.id);
    const { data } = await api.GET('/api/v1/groups/{groupId}/members', { params: { path: { groupId: row.id }, query: { limit: 1 } } });
    const m = data?.items[0];
    if (m) ontrace(m.id, m.display_name, app.id);
  }

  const counters = $derived(imp?.counters);
  const caption = $derived.by(() => {
    const ctx = imp?.context;
    if (!ctx) return '';
    const zone = ctx.zone_id ? refs.zoneName(ctx.zone_id) : 'default zone';
    return `Evaluated as: ${zone} · ${ctx.country ?? 'home country'} · ${platformLabel(ctx.platform ?? 'windows')} · ${cap(ctx.risk ?? 'low')} risk`;
  });
  const people = $derived(imp && imp.apps.length ? Math.round(imp.counters.evaluated_pairs / imp.apps.length) : 0);
</script>

<div class="flex flex-wrap items-center gap-2 border-b border-border px-4 py-3">
  <h2 id="impact-title" class="section-title mr-auto">Impact vs v{imp?.baseline_version ?? studio.publishedVersion}</h2>
  <div class="flex flex-wrap items-center gap-1.5" aria-live="polite" aria-label="Impact counters">
    {#if counters}
      {#if counters.changed_pairs === 0}
        <Badge>No changes vs v{imp?.baseline_version}</Badge>
      {:else}
        {#if counters.newly_denied}<span class="inline-flex h-6 items-center rounded-sm bg-deny-bg px-2 text-xs font-semibold text-deny">+{counters.newly_denied} newly denied</span>{/if}
        {#if counters.newly_mfa}<span class="inline-flex h-6 items-center rounded-sm bg-mfa-bg px-2 text-xs font-semibold text-mfa">+{counters.newly_mfa} newly MFA</span>{/if}
        {#if counters.no_longer_mfa}<span class="inline-flex h-6 items-center rounded-sm bg-allow-bg px-2 text-xs font-semibold text-allow">−{counters.no_longer_mfa} MFA</span>{/if}
        {#if counters.newly_allowed}<span class="inline-flex h-6 items-center rounded-sm bg-allow-bg px-2 text-xs font-semibold text-allow">+{counters.newly_allowed} newly allowed</span>{/if}
        <span class="inline-flex h-6 items-center rounded-sm bg-sunken px-2 text-xs font-semibold text-muted">{counters.changed_pairs} cells changed</span>
      {/if}
    {/if}
  </div>
</div>
<div class="flex flex-wrap items-center gap-x-4 gap-y-1 border-b border-border px-4 py-2 text-xs text-muted">
  <span>{caption || 'Evaluated as: default zone · home country · Windows · Low risk'}</span>
  <label class="ml-auto inline-flex items-center gap-2">
    <Switch size="sm" checked={studio.useSimCtx} label="Use simulator context" onchange={(v) => { studio.useSimCtx = v; void studio.runImpact(); }} />Use simulator context
  </label>
  <label class="inline-flex items-center gap-2">
    <Switch size="sm" checked={studio.onlyChanged} label="Show only changed" onchange={(v) => (studio.onlyChanged = v)} />Show only changed <kbd class="kbd">c</kbd>
  </label>
</div>

<div class="relative p-4">
  {#if studio.impactError}
    <ErrorPanel message={studio.impactError} onretry={() => void studio.runImpact()} />
  {:else if !imp}
    <p class="mb-3 text-sm text-muted" role="status">Evaluating {refs.apps.length ? `everyone across ${refs.apps.length} apps` : 'the directory'}…</p>
    <div class="grid gap-0.5" style="grid-template-columns: 140px repeat(10, 1fr)" aria-hidden="true">
      {#each Array(66) as _, i (i)}<div class="skeleton h-6"></div>{/each}
    </div>
  {:else if !imp.groups.length || !imp.apps.length}
    <EmptyState message="Nothing to evaluate. Add groups and apps first." />
  {:else}
    {#if studio.impactLoading}<p class="absolute right-4 top-1 text-xs text-muted" role="status">Updating…</p>{/if}
    <div class="overflow-x-auto transition-opacity {studio.impactLoading ? 'opacity-60' : ''}">
      <div role="grid" aria-labelledby="impact-title" aria-rowcount={rows.length + 1} bind:this={gridEl} class="w-full min-w-fit pr-12">
        <div role="row" class="flex items-end">
          <div role="columnheader" class="w-[148px] shrink-0"><span class="sr-only">Group</span></div>
          {#each imp.apps as a (a.id)}
            <div role="columnheader" class="relative h-[88px] min-w-[28px] max-w-[76px] flex-1" title={a.display_name}>
              <span class="absolute bottom-1 left-1/2 block w-[110px] origin-bottom-left -rotate-45 truncate text-xs text-muted">{a.display_name}</span>
            </div>
          {/each}
        </div>
        {#each rows as row, ri (row.kind + row.id + (row.kind === 'user' ? row.groupId : ''))}
          <div role="row" class="flex items-center py-0.5">
            <div role="rowheader" class="flex w-[148px] shrink-0 items-center gap-1 pr-2 text-sm">
              {#if row.kind === 'group'}
                <button type="button" class="flex h-6 w-5 items-center justify-center rounded-sm text-muted hover:bg-sunken" aria-expanded={studio.expanded.includes(row.id)} aria-label="{studio.expanded.includes(row.id) ? 'Collapse' : 'Expand'} {row.name} to people" onclick={() => studio.toggleExpand(row.id)}>
                  <Icon name={studio.expanded.includes(row.id) ? 'chevron-down' : 'chevron-right'} size={12} />
                </button>
                <span class="min-w-0 flex-1 truncate" title={row.name}>{row.name}</span>
                <span class="tabular text-xs text-muted">{row.count}</span>
              {:else}
                <span class="w-5"></span><span class="min-w-0 flex-1 truncate pl-2 text-xs text-muted" title={row.name}>{row.name}</span>
              {/if}
            </div>
            {#each imp.apps as a, ci (a.id)}
              {@const active = pos.r === ri && pos.c === ci}
              <div role="gridcell" class="min-w-[28px] max-w-[76px] flex-1 px-px">
                {#if row.kind === 'group'}
                  {@const cell = row.cells[ci]}
                  {#if cell}
                    {@const na = allNotAssigned(row, cell)}
                    {@const mixed = [cell.counts.allow, cell.counts.mfa, cell.counts.deny].filter(Boolean).length > 1}
                    {@const dim = studio.onlyChanged && !cell.changed}
                    <button
                      type="button"
                      data-cell="{ri}-{ci}"
                      tabindex={active ? 0 : -1}
                      aria-label={groupLabel(row, cell, a.display_name)}
                      onkeydown={(e) => cellKey(e, ri, ci)}
                      onfocus={() => (pos = { r: ri, c: ci })}
                      onclick={(e) => openCell(row, ci, e.currentTarget)}
                      class="relative flex h-7 w-full items-center justify-center overflow-hidden rounded-xs {na ? 'hatch text-faint' : FILL[cell.outcome]}
                        {cell.changed && !na ? 'ring-2 ring-changed ring-inset' : ''} {dim ? 'opacity-35' : ''}"
                    >
                      {#if !na}<Icon name={GLYPH[cell.outcome]} size={11} />{/if}
                      {#if cell.changed && !na}<span class="absolute right-0.5 top-0.5 size-1.5 rounded-full bg-changed" aria-hidden="true"></span>{/if}
                      {#if mixed && !na}
                        {@const t = total(cell.counts)}
                        <span class="absolute inset-x-0.5 bottom-0.5 flex h-[3px] overflow-hidden rounded-full" aria-hidden="true">
                          <span class="bg-allow" style="width:{(cell.counts.allow / t) * 100}%"></span>
                          <span class="bg-mfa" style="width:{(cell.counts.mfa / t) * 100}%"></span>
                          <span class="bg-deny" style="width:{(cell.counts.deny / t) * 100}%"></span>
                        </span>
                      {/if}
                    </button>
                  {/if}
                {:else}
                  {@const uc = row.cells.find((x) => x.app_id === a.id)}
                  {#if uc}
                    <button
                      type="button"
                      data-cell="{ri}-{ci}"
                      tabindex={active ? 0 : -1}
                      aria-label="{row.name}, {a.display_name}: {uc.outcome}{uc.changed ? ` (was ${uc.published_outcome})` : ''}. Trace in simulator"
                      onkeydown={(e) => cellKey(e, ri, ci)}
                      onfocus={() => (pos = { r: ri, c: ci })}
                      onclick={(e) => openCell(row, ci, e.currentTarget)}
                      class="relative flex h-5 w-full items-center justify-center rounded-xs {FILL[uc.outcome]} {uc.changed ? 'ring-2 ring-changed ring-inset' : ''} {studio.onlyChanged && !uc.changed ? 'opacity-35' : ''}"
                    ><Icon name={GLYPH[uc.outcome]} size={10} /></button>
                  {/if}
                {/if}
              </div>
            {/each}
          </div>
        {/each}
      </div>
    </div>
  {/if}
</div>

<div class="flex flex-wrap items-center gap-3 border-t border-border px-4 py-2.5 text-xs text-muted">
  <span class="inline-flex h-5 items-center gap-1 rounded-sm bg-allow-bg px-1.5 font-semibold text-allow"><Icon name="check" size={10} />Allow</span>
  <span class="inline-flex h-5 items-center gap-1 rounded-sm bg-mfa-bg px-1.5 font-semibold text-mfa"><Icon name="mfa" size={10} />MFA</span>
  <span class="inline-flex h-5 items-center gap-1 rounded-sm bg-deny-bg px-1.5 font-semibold text-deny"><Icon name="deny" size={10} />Deny</span>
  <span class="inline-flex items-center gap-1"><span class="inline-block size-3 rounded-xs ring-2 ring-changed ring-inset"></span>Changed vs published</span>
  <span class="inline-flex items-center gap-1"><span class="hatch inline-block size-3 rounded-xs"></span>Not assigned</span>
  {#if imp}<span class="ml-auto">Evaluated {people} people × {imp.apps.length} apps in {imp.computed_ms < 1000 ? `${imp.computed_ms} ms` : `${(imp.computed_ms / 1000).toFixed(1)} s`}</span>{/if}
</div>

{#if pop}
  {@const p = pop}
  <Popover anchor={p.anchor} label="{p.row.name} on {p.app.display_name}" onclose={() => (pop = null)} width={280}>
    <p class="mb-2 font-semibold">{p.row.name} · {p.app.display_name}</p>
    <table class="w-full text-xs">
      <thead><tr class="text-muted"><th class="text-left font-medium">Outcome</th><th class="text-right font-medium">Draft</th><th class="text-right font-medium">Published</th></tr></thead>
      <tbody>
        {#each ['allow', 'mfa', 'deny'] as const as o (o)}
          <tr><td>{o === 'mfa' ? 'MFA' : cap(o)}</td><td class="tabular text-right">{p.cell.counts[o]}</td><td class="tabular text-right text-muted">{p.cell.published_counts[o]}</td></tr>
        {/each}
      </tbody>
    </table>
    {#if p.cell.not_assigned}<p class="mt-2 text-xs text-muted">{p.cell.not_assigned} not assigned to this app (counted as deny, never changes).</p>{/if}
    {#if p.cell.changed}<p class="mt-1 text-xs text-changed">{p.cell.changed} people changed vs published.</p>{/if}
    <Button size="sm" class="mt-3 w-full" onclick={traceSample}>Trace a sample user</Button>
  </Popover>
{/if}
