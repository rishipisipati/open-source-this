<script lang="ts">
  // Analyze: matrix (codes x labels), sorter builder, instance list with a docked mini player,
  // practice score (sim). All numbers come from the API; the UI only sends query structure.
  import { onDestroy, tick } from 'svelte';
  import { api, unwrap, reason } from '../lib/api/client';
  import type { Instance, Match, Matrix, PlaylistSummary, PracticeScore, SorterCondition, SorterResult } from '../lib/api/types';
  import { routeId } from '../lib/params.svelte';
  import { router, link } from '../lib/router.svelte';
  import { shell } from '../lib/stores/shell.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { Transport, transportKey } from '../lib/transport.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { cvar } from '../lib/codes';
  import { int, percent } from '../lib/format';
  import { mmss, tc, matchTitle, parseTc } from '../lib/time';
  import Player from '../lib/hm/Player.svelte';
  import Table from '../lib/components/Table.svelte';
  import type { Column } from '../lib/components/table';
  import Tabs from '../lib/components/Tabs.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Select from '../lib/components/Select.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import SkeletonRows from '../lib/components/SkeletonRows.svelte';

  const id = $derived(routeId());
  const mini = new Transport();
  let match = $state<Match | null>(null);
  let matrix = $state<Matrix | null>(null);
  let pageState = $state<'loading' | 'error' | 'ready'>('loading');
  let tab = $state<'matrix' | 'score'>(router.query.get('tab') === 'score' ? 'score' : 'matrix');
  let metric = $state<'count' | 'duration'>('count');

  async function load() {
    pageState = 'loading';
    try {
      const [m, mx] = await Promise.all([
        unwrap(api.GET('/api/matches/{matchId}', { params: { path: { matchId: id } } })),
        unwrap(api.GET('/api/matches/{matchId}/matrix', { params: { path: { matchId: id } } })),
      ]);
      match = m;
      matrix = mx;
      shell.crumb = { id: m.id, name: matchTitle(m), view: 'analyze' };
      pageState = 'ready';
      void runQuery();
    } catch {
      pageState = 'error';
    }
  }
  $effect(() => {
    if (id) void load();
  });
  onDestroy(() => {
    shell.crumb = null;
    mini.pause();
  });

  // ---- sorter builder (structure only; evaluation + plain words come from the API)
  type Cond = { key: number; join: 'and' | 'or'; negate: boolean; ref: string };
  let ck = 0;
  let conds = $state<Cond[]>([]);
  let period = $state<'all' | '1' | '2' | '3'>('all');
  let fromTxt = $state('');
  let toTxt = $state('');
  let result = $state<SorterResult | null>(null);
  let qState = $state<'loading' | 'error' | 'ready'>('loading');
  let qSeq = 0;
  const refOptions = $derived([
    { value: '', label: 'Pick a code or label' },
    ...(matrix?.rows ?? []).map((r) => ({ value: `code:${r.button_id}`, label: `Code: ${r.code_name}` })),
    ...(matrix?.label_groups ?? []).flatMap((g) => g.labels.map((l) => ({ value: `label:${l.id}`, label: `${g.name}: ${l.name}` }))),
    { value: 'any_label', label: 'Any label' },
  ]);
  const invalid = $derived(conds.some((c) => !c.ref));
  const rangeErr = $derived((fromTxt && parseTc(fromTxt) == null) || (toTxt && parseTc(toTxt) == null) ? 'Use mm:ss.' : null);
  function toQuery() {
    const conditions: SorterCondition[] = conds.map((c, i) => {
      const [ref, rid] = c.ref.split(':');
      const base: SorterCondition = { ref: ref as SorterCondition['ref'], negate: c.negate, join: i ? c.join : 'and' };
      return rid ? { ...base, id: Number(rid) } : base;
    });
    const f = parseTc(fromTxt);
    const t = parseTc(toTxt);
    return { conditions, ...(f != null ? { from_ms: f } : {}), ...(t != null ? { to_ms: t } : {}), period: period === 'all' ? null : Number(period) };
  }
  async function runQuery() {
    if (invalid || rangeErr) return;
    const my = ++qSeq;
    qState = result ? 'ready' : 'loading';
    try {
      const r = await unwrap(api.POST('/api/matches/{matchId}/sorter', { params: { path: { matchId: id } }, body: toQuery() }));
      if (my !== qSeq) return;
      result = r;
      qState = 'ready';
    } catch {
      if (my === qSeq) qState = 'error';
    }
  }
  let qTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    void JSON.stringify(conds);
    void period;
    void fromTxt;
    void toTxt;
    if (pageState !== 'ready') return;
    clearTimeout(qTimer);
    qTimer = setTimeout(() => void runQuery(), 200);
  });
  function addCond() {
    conds = [...conds, { key: ++ck, join: 'and', negate: false, ref: '' }];
  }
  function reset() {
    conds = [];
    period = 'all';
    fromTxt = '';
    toTxt = '';
  }
  async function applyCell(buttonId: number, labelRef: string | null) {
    conds = [{ key: ++ck, join: 'and', negate: false, ref: `code:${buttonId}` }];
    if (labelRef === 'none') conds.push({ key: ++ck, join: 'and', negate: true, ref: 'any_label' });
    else if (labelRef) conds.push({ key: ++ck, join: 'and', negate: false, ref: labelRef });
    await runQuery();
    await tick();
    document.getElementById('instance-list')?.scrollIntoView({ block: 'start', behavior: 'smooth' });
  }

  // ---- matrix
  const labels = $derived((matrix?.label_groups ?? []).flatMap((g) => g.labels.map((l) => ({ ...l, group: g.name }))));
  const maxCell = $derived(Math.max(1, ...(matrix?.rows ?? []).flatMap((r) => [...r.cells.map((c) => (metric === 'count' ? c.count : c.duration_ms)), metric === 'count' ? r.no_label.count : r.no_label.duration_ms])));
  function heat(token: string, v: number): string {
    if (!v) return '';
    const pct = Math.round(12 + 23 * (v / maxCell));
    return `background: color-mix(in srgb, var(--u-${token}) ${pct}%, transparent)`;
  }
  function gridKey(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    const r = Number(el.dataset.r);
    const c = Number(el.dataset.c);
    if (Number.isNaN(r)) return;
    const d: Record<string, [number, number]> = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] };
    const mv = d[e.key];
    if (!mv) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).querySelector<HTMLElement>(`[data-r="${r + mv[0]}"][data-c="${c + mv[1]}"]`)?.focus();
  }
  function val(t: { count: number; duration_ms: number }) {
    return metric === 'count' ? t.count : t.duration_ms;
  }

  // ---- instance list + mini player
  let playing = $state<Instance | null>(null);
  function play(i: Instance) {
    playing = i;
    mini.playRange(i.start_ms, i.end_ms ?? i.start_ms + 5000);
  }
  function step(dir: 1 | -1) {
    const list = result?.instances ?? [];
    const i = playing ? list.findIndex((x) => x.id === playing?.id) : -1;
    const n = list[i + dir];
    if (n) play(n);
  }
  const columns: Column<Instance>[] = [
    { key: 'start_ms', label: 'Time' },
    { key: 'code_name', label: 'Code' },
    { key: 'labels', label: 'Labels' },
    { key: 'dur', label: 'Duration', align: 'right' },
    { key: 'play', label: 'Play', align: 'right' },
  ];
  let saving = $state(false);
  async function saveAsPlaylist() {
    if (!result?.instances.length) return;
    saving = true;
    try {
      const p = await unwrap(api.POST('/api/playlists', { body: { name: result.description || 'All instances', instance_ids: result.instances.map((i) => i.id) } }));
      toasts.success('Playlist created.');
      router.go(`/playlists/${p.id}`);
    } catch (e) {
      toasts.error(`Couldn't create the playlist. ${reason(e)}`);
    } finally {
      saving = false;
    }
  }
  // Alt+Enter: add the focused instance to a playlist
  let addFor = $state<Instance | null>(null);
  let playlists = $state<PlaylistSummary[]>([]);
  let addTo = $state('');
  async function openAdd(i: Instance) {
    addFor = i;
    try {
      playlists = await unwrap(api.GET('/api/playlists'));
      addTo = playlists[0] ? String(playlists[0].id) : '';
    } catch {
      playlists = [];
    }
  }
  async function doAdd() {
    if (!addFor || !addTo) return;
    try {
      await unwrap(api.POST('/api/playlists/{playlistId}/items', { params: { path: { playlistId: Number(addTo) } }, body: { items: [{ instance_id: addFor.id }] } }));
      toasts.success('Clip added to playlist.');
      addFor = null;
    } catch (e) {
      toasts.error(`Couldn't add the clip. ${reason(e)}`);
    }
  }
  function listKey(e: KeyboardEvent) {
    const tr = (e.target as HTMLElement).closest('tr[data-row]');
    if (!tr || e.key !== 'Enter' || !e.altKey) return;
    const idx = Array.from(tr.parentElement?.querySelectorAll('tr[data-row]') ?? []).indexOf(tr);
    const inst = result?.instances[idx];
    if (inst) {
      e.preventDefault();
      e.stopPropagation();
      void openAdd(inst);
    }
  }

  // ---- practice score
  let score = $state<PracticeScore | null>(null);
  let scoreState = $state<'idle' | 'loading' | 'error' | 'ready'>('idle');
  let tolTxt = $state('1.5');
  async function check() {
    const tol = Math.round(Number(tolTxt) * 1000);
    if (!Number.isFinite(tol) || tol < 100 || tol > 10000) return;
    scoreState = 'loading';
    try {
      score = await unwrap(api.GET('/api/matches/{matchId}/practice-score', { params: { path: { matchId: id }, query: { tolerance_ms: tol } } }));
      scoreState = 'ready';
    } catch {
      scoreState = 'error';
    }
  }
  function seekTo(ms: number) {
    playing = null;
    mini.playRange(Math.max(0, ms - 2000), ms + 3000);
  }
  const tolErr = $derived.by(() => {
    const n = Number(tolTxt);
    return Number.isFinite(n) && n >= 0.1 && n <= 10 ? null : 'Between 0.1 and 10 s.';
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if (e.shiftKey && e.key === 'R') {
      e.preventDefault();
      reset();
      return;
    }
    if ((e.target as Element).closest?.('tr[data-row], [role="slider"], button, a')) {
      if (e.key === ' ') return;
    }
    if ([' ', 'k', 'K', 'j', 'J', 'l', 'L', ',', '.', '<', '>'].includes(e.key)) transportKey(e, mini);
  }
  const offsetWords = (ms: number | null) => (ms == null ? 'n/a' : `${Math.abs(ms)} ms ${ms < 0 ? 'early' : 'late'}`);
</script>

<svelte:window {onkeydown} />

{#snippet cellText(what: string, t: { count: number; duration_ms: number })}
  {#if metric === 'count'}
    <span class="sr-only">{what}: </span><span class="text-base font-semibold">{t.count}</span><span class="sr-only"> instances, </span>
    <span class="text-2xs text-ink">{mmss(t.duration_ms)}</span><span class="sr-only"> total</span>
  {:else}
    <span class="sr-only">{what}: </span><span class="text-base font-semibold">{mmss(t.duration_ms)}</span><span class="sr-only"> total, </span>
    <span class="text-2xs text-ink">{t.count}<span aria-hidden="true">x</span></span><span class="sr-only"> instances</span>
  {/if}
{/snippet}

<div class="flex flex-none gap-3 p-3" style="height: calc(100vh - 56px)">
  {#if pageState === 'error'}
    <div class="grid flex-1 place-items-center" data-state="error"><ErrorState message="Couldn't open this session." onretry={load} /></div>
  {:else if pageState === 'loading' || !match || !matrix}
    <div class="flex-1" aria-busy="true"><h1 class="sr-only">Loading session</h1><table class="w-full"><tbody><SkeletonRows rows={8} cols={6} /></tbody></table></div>
  {:else}
    <!-- Sorter builder -->
    <aside class="u-card flex w-[340px] flex-none flex-col gap-3 overflow-auto p-3" aria-label="Sorter">
      <h2 class="text-base font-semibold">Sorter</h2>
      <p class="rounded-sm bg-surface-2 px-3 py-2 font-medium" aria-live="polite" data-testid="sorter-words">{result?.description || 'All instances'}</p>
      <ol class="flex flex-col gap-2">
        {#each conds as c, i (c.key)}
          <li class="flex flex-col gap-1.5">
            {#if i > 0}
              <button type="button" class="u-badge u-badge-neutral w-fit" aria-label="Operator {c.join.toUpperCase()}, click to switch" onclick={() => (c.join = c.join === 'and' ? 'or' : 'and')}>{c.join.toUpperCase()}</button>
            {/if}
            <div class="flex items-center gap-1.5 rounded-sm p-1 {c.negate ? 'bg-danger-soft' : 'bg-accent-soft'}">
              <button type="button" class="u-btn h-7 px-2 text-xs {c.negate ? 'bg-danger text-ink-inverse' : 'u-btn-ghost'}" aria-pressed={c.negate} onclick={() => (c.negate = !c.negate)}>NOT</button>
              <label class="sr-only" for="cond-{c.key}">Condition {i + 1}</label>
              <select id="cond-{c.key}" class="u-input u-select h-7 min-w-0 flex-1" bind:value={c.ref}>
                {#each refOptions as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
              </select>
              <button type="button" class="u-btn u-btn-ghost h-7 w-7" aria-label="Remove condition {i + 1}" onclick={() => (conds = conds.filter((x) => x.key !== c.key))}>x</button>
            </div>
          </li>
        {/each}
      </ol>
      <Button size="sm" onclick={addCond}>Add condition</Button>
      {#if invalid}<p class="text-xs text-danger-ink">Pick a code or label for every condition.</p>{/if}
      <div class="grid grid-cols-2 gap-2">
        <Input label="From" numeric placeholder="Whole match" bind:value={fromTxt} error={fromTxt && parseTc(fromTxt) == null ? 'Use mm:ss.' : null} />
        <Input label="To" numeric placeholder="Whole match" bind:value={toTxt} error={toTxt && parseTc(toTxt) == null ? 'Use mm:ss.' : null} />
      </div>
      <div class="flex flex-col gap-1"><span class="text-xs font-medium text-ink-2">Period</span>
        <Segmented label="Period" bind:value={period} options={[{ value: 'all', label: 'All' }, { value: '1', label: '1st' }, { value: '2', label: '2nd' }, { value: '3', label: 'Extra' }]} />
      </div>
      <div class="mt-auto flex flex-col gap-2 border-t border-line pt-3">
        <p class="num text-sm" aria-live="polite">{result ? `${int(result.count)} instances, ${mmss(result.total_duration_ms)} total` : ''}</p>
        <div class="flex gap-2">
          <Button size="sm" onclick={() => runQuery()} disabled={invalid || Boolean(rangeErr)}>Apply</Button>
          <Button size="sm" onclick={reset} title="Reset (Shift+R)">Reset</Button>
          <Button size="sm" variant="primary" class="ml-auto" loading={saving} disabled={!result?.instances.length} onclick={saveAsPlaylist}>Save as playlist</Button>
        </div>
      </div>
    </aside>

    <div class="flex min-w-0 flex-1 flex-col gap-3 overflow-auto">
      <h1 class="sr-only">Analyze {matchTitle(match)}</h1>
      <section class="u-card p-3" aria-label="Numbers">
        <div class="flex items-center gap-3 border-b border-line">
          {#if match.kind === 'sim'}
            <Tabs label="Analysis" idPrefix="an" bind:value={tab} tabs={[{ value: 'matrix', label: 'Matrix' }, { value: 'score', label: 'Practice score' }]} />
          {:else}
            <h2 class="py-2 text-base font-semibold">Matrix</h2>
          {/if}
          <div class="flex-1"></div>
          {#if tab === 'matrix'}<Segmented size="sm" label="Metric" bind:value={metric} options={[{ value: 'count', label: 'Count' }, { value: 'duration', label: 'Duration' }]} />{/if}
        </div>

        <div id="an-panel-matrix" role={match.kind === 'sim' ? 'tabpanel' : undefined} aria-labelledby={match.kind === 'sim' ? 'an-tab-matrix' : undefined} hidden={tab !== 'matrix'} class="overflow-auto pt-2">
          {#if matrix.grand_total.count === 0}
            <EmptyState message="No instances to count. Code the session first.">
              {#snippet action()}<a class="u-btn u-btn-primary h-8 px-3" href="/sessions/{id}/code" onclick={link}>Open Code</a>{/snippet}
            </EmptyState>
          {:else}
            <!-- svelte-ignore a11y_no_noninteractive_element_interactions (arrow-key grid navigation between cell buttons) -->
            <table class="u-table" data-testid="matrix" onkeydown={gridKey}>
              <caption class="sr-only">Codes by labels, {metric}</caption>
              <thead>
                <tr>
                  <th rowspan="2" scope="col">Code</th>
                  {#each matrix.label_groups as g (g.id)}<th colspan={g.labels.length} scope="colgroup" class="text-center">{g.name}</th>{/each}
                  <th rowspan="2" scope="col" class="text-right">No label</th>
                  <th rowspan="2" scope="col" class="text-right">Total</th>
                </tr>
                <tr>{#each labels as l (l.id)}<th scope="col" class="text-right">{l.name}</th>{/each}</tr>
              </thead>
              <tbody>
                {#each matrix.rows as r, ri (r.button_id)}
                  <tr>
                    <th scope="row" class="whitespace-nowrap px-3 text-left font-medium"><i class="u-swatch h-code mr-2" style={cvar(r.color_token)}></i>{r.code_name}</th>
                    {#each r.cells as c, ci (c.label_id)}
                      {@const l = labels[ci]}
                      <td class="p-0.5" style={heat(r.color_token, val(c))}>
                        <button
                          type="button"
                          data-r={ri}
                          data-c={ci}
                          class="num flex w-full flex-col items-end rounded-xs px-2 py-1 {c.count ? 'hover:bg-surface-2' : 'cursor-default text-ink-3'}"
                          aria-disabled={c.count ? undefined : 'true'}
                          onclick={() => c.count && applyCell(r.button_id, `label:${c.label_id}`)}
                        >
                          {@render cellText(`${r.code_name}, ${l?.name}`, c)}
                        </button>
                      </td>
                    {/each}
                    <td class="p-0.5" style={heat(r.color_token, val(r.no_label))}>
                      <button type="button" data-r={ri} data-c={r.cells.length} class="num flex w-full flex-col items-end rounded-xs px-2 py-1 {r.no_label.count ? 'hover:bg-surface-2' : 'cursor-default text-ink-3'}" aria-disabled={r.no_label.count ? undefined : 'true'} onclick={() => r.no_label.count && applyCell(r.button_id, 'none')}>
                        {@render cellText(`${r.code_name}, no label`, r.no_label)}
                      </button>
                    </td>
                    <td class="p-0.5">
                      <button type="button" data-r={ri} data-c={r.cells.length + 1} class="num flex w-full flex-col items-end rounded-xs px-2 py-1 font-semibold hover:bg-surface-2" onclick={() => applyCell(r.button_id, null)}>
                        {@render cellText(`${r.code_name}, total`, r.total)}
                      </button>
                    </td>
                  </tr>
                {/each}
              </tbody>
              <tfoot>
                <tr class="sticky bottom-0 bg-surface">
                  <th scope="row" class="px-3 text-left">Total</th>
                  {#each matrix.column_totals as c (c.label_id)}<td class="num px-2 text-right font-semibold">{metric === 'count' ? c.count : mmss(c.duration_ms)}</td>{/each}
                  <td></td>
                  <td class="num px-2 text-right font-semibold">{metric === 'count' ? matrix.grand_total.count : mmss(matrix.grand_total.duration_ms)}</td>
                </tr>
              </tfoot>
            </table>
          {/if}
        </div>

        {#if match.kind === 'sim'}
          <div id="an-panel-score" role="tabpanel" aria-labelledby="an-tab-score" hidden={tab !== 'score'} class="flex flex-col gap-3 pt-3">
            <div class="flex items-end gap-2">
              <Input label="Tolerance (s)" numeric bind:value={tolTxt} error={tolErr} class="w-32" />
              <Button variant="primary" loading={scoreState === 'loading'} disabled={Boolean(tolErr)} onclick={check}>Check my coding</Button>
            </div>
            {#if scoreState === 'error'}
              <div data-state="error"><ErrorState compact message="Couldn't score this session." onretry={check} /></div>
            {:else if scoreState === 'ready' && score}
              {#if score.instance_count === 0}
                <EmptyState compact message="Nothing to score yet. Code this drill first." />
              {:else}
                <div class="grid grid-cols-3 gap-2">
                  <div class="rounded-md bg-surface-2 p-3"><div class="text-xs text-ink-2">Precision</div><div class="num text-2xl font-semibold">{percent(score.precision, 1)}</div></div>
                  <div class="rounded-md bg-surface-2 p-3"><div class="text-xs text-ink-2">Recall</div><div class="num text-2xl font-semibold">{percent(score.recall, 1)}</div></div>
                  <div class="rounded-md bg-surface-2 p-3"><div class="text-xs text-ink-2">Mean offset</div><div class="num text-2xl font-semibold">{offsetWords(score.mean_offset_ms)}</div></div>
                </div>
                <p class="text-xs text-ink-3">Scored against the simulator's true events. {score.matched_count} of {score.event_count} events matched, {score.instance_count} instances checked.</p>
                <div class="grid grid-cols-2 gap-3">
                  <div><h3 class="u-section-h">Missed events ({score.missed.length})</h3>
                    <ul class="max-h-48 overflow-auto">{#each score.missed as ev (ev.id)}<li><button type="button" class="flex w-full gap-2 rounded-sm px-2 py-1 text-left hover:bg-surface-2" onclick={() => seekTo(ev.t_ms)}><span class="num">{tc(ev.t_ms)}</span><span class="capitalize">{ev.event.replace('_', ' ')}</span><span class="text-ink-3">{ev.side}</span></button></li>{/each}</ul>
                  </div>
                  <div><h3 class="u-section-h">Extra instances ({score.extra.length})</h3>
                    <ul class="max-h-48 overflow-auto">{#each score.extra as ex (ex.instance_id)}<li><button type="button" class="flex w-full gap-2 rounded-sm px-2 py-1 text-left hover:bg-surface-2" onclick={() => seekTo(ex.t_ms)}><span class="num">{tc(ex.t_ms)}</span><span>{ex.code_name}</span></button></li>{/each}</ul>
                  </div>
                </div>
              {/if}
            {:else if scoreState === 'idle'}
              <p class="text-ink-2">{match.instance_count === 0 ? 'Nothing to score yet. Code this drill first.' : 'Run a check to compare your coding with what really happened.'}</p>
            {/if}
          </div>
        {/if}
      </section>

      <section id="instance-list" class="u-card" aria-label="Instances">
        <h2 class="px-3 pt-3 text-base font-semibold">Instances</h2>
        {#if qState === 'error'}
          <div class="p-6" data-state="error"><ErrorState message="Couldn't run this query." onretry={runQuery} /></div>
        {:else if result && result.instances.length === 0}
          <EmptyState message="Nothing matches this query.">{#snippet action()}<Button onclick={reset}>Reset</Button>{/snippet}</EmptyState>
        {:else}
          <div onkeydowncapture={listKey} role="presentation">
            <Table caption="Matching instances" {columns} rows={result?.instances ?? []} key={(r) => r.id} loading={qState === 'loading' && !result} onrowclick={play} selected={playing?.id}>
              {#snippet row(i)}
                <td class="num">{tc(i.start_ms)}</td>
                <td><span class="inline-flex items-center gap-2"><i class="u-swatch h-code" style={cvar(i.color_token)}></i>{i.code_name}</span></td>
                <td><span class="flex flex-wrap gap-1">{#each i.labels as l (l.id)}<Badge>{l.name}</Badge>{/each}</span></td>
                <td class="r num">{i.end_ms == null ? 'running' : mmss(i.end_ms - i.start_ms)}</td>
                <td class="r"><Button size="sm" aria-label="Play {i.code_name} at {mmss(i.start_ms)}" onclick={(e) => { e.stopPropagation(); play(i); }}>Play</Button></td>
              {/snippet}
            </Table>
          </div>
        {/if}
      </section>
    </div>

    <aside class="u-card flex w-[360px] flex-none flex-col gap-2 p-2" aria-label="Mini player">
      <Player transport={mini} matchId={match.id} kind={match.kind} durationMs={match.duration_ms} periods={match.periods} compact onprev={() => step(-1)} onnext={() => step(1)} />
      <p class="px-1 text-xs text-ink-2">{playing ? `${playing.code_name} at ${tc(playing.start_ms)}` : 'Click an instance to play it.'}</p>
    </aside>
  {/if}
</div>

<Modal open={addFor != null} title="Add to playlist" onclose={() => (addFor = null)}>
  {#if playlists.length}
    <Select label="Playlist" bind:value={addTo} options={playlists.map((p) => ({ value: String(p.id), label: p.name }))} />
  {:else}
    <p class="text-ink-2">No playlists yet. Use Save as playlist to create one.</p>
  {/if}
  {#snippet footer()}
    <Button onclick={() => (addFor = null)}>Cancel</Button>
    <Button variant="primary" disabled={!addTo} onclick={doAdd}>Add clip</Button>
  {/snippet}
</Modal>
