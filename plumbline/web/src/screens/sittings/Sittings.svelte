<script lang="ts">
  import { untrack } from 'svelte';
  import { api, toApiError, unwrap, type Candidate, type Sitting, type SittingSummary } from '../../lib/api/client';
  import { navigate, router } from '../../lib/router.svelte';
  import { dateTime, int, multiplierText, windowText } from '../../lib/format';
  import { toast } from '../../lib/toast.svelte';
  import { announce, pageKey } from '../../lib/ui.svelte';
  import Button from '../../lib/components/Button.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import IconButton from '../../lib/components/IconButton.svelte';
  import Input from '../../lib/components/Input.svelte';
  import ItemStatus from '../../lib/components/ItemStatus.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import Select from '../../lib/components/Select.svelte';
  import Skeleton from '../../lib/components/Skeleton.svelte';
  import StatusChip from '../../lib/components/StatusChip.svelte';
  import Drawer from '../../lib/components/Drawer.svelte';
  import Table, { type Column } from '../../lib/components/Table.svelte';
  import SittingDrawer from './SittingDrawer.svelte';

  let { sittingId }: { sittingId: number | null } = $props();

  const tab = $derived(router.query.get('when') === 'past' ? 'past' : 'upcoming');
  let list = $state<SittingSummary[]>([]);
  let listState = $state<'loading' | 'error' | 'ready'>('loading');
  let detail = $state<Sitting | null>(null);
  let detailState = $state<'idle' | 'loading' | 'error' | 'ready'>('idle');
  let rosterSel = $state(-1);
  let roster = $state<ReturnType<typeof Table<Candidate>> | null>(null);

  let sittingOpen = $state(false);
  let editing = $state<Sitting | null>(null);
  let addOpen = $state(false);
  let cName = $state('');
  let cEmail = $state('');
  let cAcc = $state<string | number>('1');
  let cErrors = $state<Record<string, string>>({});
  let adding = $state(false);
  let removeTarget = $state<Candidate | null>(null);
  let removing = $state(false);
  let simOpen = $state(false);
  let simN = $state<string | number>(400);
  let simSeed = $state<string | number>('');
  let simulating = $state(false);

  let listSeq = 0;
  async function loadList() {
    const my = ++listSeq;
    listState = 'loading';
    try {
      const r = await unwrap(api.GET('/api/sittings', { params: { query: { when: tab } } }));
      if (my !== listSeq) return;
      list = r;
      listState = 'ready';
      if (sittingId === null && r.length) navigate(`/sittings/${r[0].id}${tab === 'past' ? '?when=past' : ''}`, { replace: true });
    } catch {
      if (my === listSeq) listState = 'error';
    }
  }
  $effect(() => {
    void tab;
    untrack(() => void loadList());
  });

  let detailSeq = 0;
  async function loadDetail(id: number, quiet = false) {
    const my = ++detailSeq;
    if (!quiet) detailState = 'loading';
    try {
      const d = await unwrap(api.GET('/api/sittings/{sittingId}', { params: { path: { sittingId: id } } }));
      if (my !== detailSeq) return;
      detail = d;
      detailState = 'ready';
    } catch {
      if (my === detailSeq) detailState = 'error';
    }
  }
  $effect(() => {
    const id = sittingId;
    untrack(() => {
      if (id === null) {
        detail = null;
        detailState = 'idle';
      } else void loadDetail(id);
    });
  });

  function refreshSummary(s: Sitting) {
    list = list.map((x) => (x.id === s.id ? { ...x, ...s } : x));
  }

  async function copy(code: string, quiet = false) {
    try {
      await navigator.clipboard.writeText(code);
      if (!quiet) {
        toast.success(`Access code ${code} copied.`);
        announce(`Access code ${code} copied.`);
      }
      return true;
    } catch {
      if (!quiet) toast.error('Could not copy. Select the code and copy it manually.');
      return false;
    }
  }

  async function addCandidate(e: SubmitEvent) {
    e.preventDefault();
    if (!detail) return;
    const errs: Record<string, string> = {};
    if (!cName.trim()) errs.name = 'Enter the candidate name.';
    if (!/^\S+@\S+\.\S+$/.test(cEmail.trim())) errs.email = 'Enter a valid email address.';
    cErrors = errs;
    if (Object.keys(errs).length) return;
    adding = true;
    try {
      const c = await unwrap(
        api.POST('/api/sittings/{sittingId}/candidates', {
          params: { path: { sittingId: detail.id } },
          body: { name: cName.trim(), email: cEmail.trim(), accommodation: Number(cAcc) },
        }),
      );
      const copied = await copy(c.access_code, true);
      const msg = copied ? `Candidate added. Access code ${c.access_code} copied.` : `Candidate added. Access code ${c.access_code}.`;
      toast.success(msg);
      announce(msg);
      addOpen = false;
      cName = '';
      cEmail = '';
      cAcc = '1';
      const fresh = !detail.candidates.some((x) => x.id === c.id);
      detail = { ...detail, candidates: [...detail.candidates.filter((x) => x.id !== c.id), c], seats_used: detail.seats_used + (fresh ? 1 : 0) };
      refreshSummary(detail);
      void loadDetail(detail.id, true);
    } catch (e2) {
      const err = toApiError(e2);
      toast.error(
        err.code === 'sitting-full'
          ? 'This sitting is full. Raise the seat capacity with Edit sitting, then add the candidate.'
          : err.code === 'candidate-exists'
            ? 'That email is already registered for this sitting.'
            : `Could not add the candidate. ${err.status === 0 ? 'The server did not respond.' : (err.problem?.detail ?? err.message)}`,
      );
    } finally {
      adding = false;
    }
  }

  async function removeCandidate() {
    if (!detail || !removeTarget) return;
    removing = true;
    const c = removeTarget;
    try {
      await unwrap(api.DELETE('/api/sittings/{sittingId}/candidates/{candidateId}', { params: { path: { sittingId: detail.id, candidateId: c.id } } }));
      detail = { ...detail, candidates: detail.candidates.filter((x) => x.id !== c.id), seats_used: Math.max(0, detail.seats_used - 1) };
      refreshSummary(detail);
      toast.success(`${c.name} removed. Their access code no longer works.`);
      removeTarget = null;
    } catch (e) {
      const err = toApiError(e);
      toast.error(err.code === 'attempt-submitted' ? `${c.name} has submitted an attempt and cannot be removed.` : `Could not remove ${c.name}. ${err.message}`);
      removeTarget = null;
    } finally {
      removing = false;
    }
  }

  async function simulate(e: SubmitEvent) {
    e.preventDefault();
    if (!detail) return;
    const n = Number(simN);
    if (!(n >= 1 && n <= 2000)) {
      toast.warning('Choose between 1 and 2000 candidates.');
      return;
    }
    simulating = true;
    try {
      const r = await unwrap(
        api.POST('/api/sittings/{sittingId}/simulate', {
          params: { path: { sittingId: detail.id } },
          body: { n, seed: simSeed === '' ? undefined : Number(simSeed) },
        }),
      );
      simOpen = false;
      const formId = detail.form_id;
      const sid = detail.id;
      toast.success(`Simulated ${r.simulated} candidates. Results are ready.`, { label: 'Open results', run: () => navigate(`/results/${formId}?sitting=${sid}`) });
      void loadDetail(detail.id, true);
      void loadList();
    } catch (e2) {
      toast.error(`Simulation failed. ${toApiError(e2).message}`);
    } finally {
      simulating = false;
    }
  }

  function onKey(e: KeyboardEvent) {
    if (!pageKey(e)) return;
    const inRoster = !!(e.target as HTMLElement).closest?.('[data-roster]');
    if (e.key === 'j' || e.key === 'k') {
      e.preventDefault();
      const d = e.key === 'j' ? 1 : -1;
      if (inRoster) roster?.move(d);
      else if (list.length) {
        const i = list.findIndex((s) => s.id === sittingId);
        const next = list[Math.max(0, Math.min(list.length - 1, i + d))];
        if (next) {
          navigate(`/sittings/${next.id}${tab === 'past' ? '?when=past' : ''}`, { replace: true });
          queueMicrotask(() => document.querySelector<HTMLElement>(`[data-sitting="${next.id}"]`)?.focus());
        }
      }
    } else if (e.key === 'n' && detail) {
      e.preventDefault();
      addOpen = true;
    } else if ((e.key === 'x' || e.key === 'c') && detail && inRoster && rosterSel >= 0) {
      const c = detail.candidates[rosterSel];
      if (!c) return;
      e.preventDefault();
      if (e.key === 'x') removeTarget = c;
      else void copy(c.access_code);
    }
  }

  const columns: Column[] = [
    { key: 'name', label: 'Candidate' },
    { key: 'email', label: 'Email' },
    { key: 'code', label: 'Access code', width: '200px' },
    { key: 'acc', label: 'Time', width: '110px' },
    { key: 'status', label: 'Attempt', width: '130px' },
    { key: 'actions', label: 'Actions', align: 'right', width: '90px', srLabel: 'Actions' },
  ];
  const accOptions = [1, 1.25, 1.5, 1.75, 2, 2.25, 2.5, 2.75, 3].map((v) => ({ value: String(v), label: v === 1 ? 'Standard time' : multiplierText(v) }));
  const seatPct = $derived(detail ? Math.min(100, (detail.seats_used / Math.max(1, detail.capacity)) * 100) : 0);
</script>

<svelte:window onkeydown={onKey} />

<div class="grid h-full grid-cols-[360px_minmax(0,1fr)]">
  <section aria-label="Sittings" class="flex min-h-0 flex-col border-r border-border bg-surface">
    <div class="flex items-center gap-2 px-4 pt-4 pb-3">
      <h1 class="font-display text-xl font-semibold text-fg">Sittings</h1>
      <Button
        size="sm"
        variant="primary"
        icon="plus"
        class="ml-auto"
        onclick={() => {
          editing = null;
          sittingOpen = true;
        }}>New sitting</Button
      >
    </div>
    <div role="tablist" aria-label="When" class="flex gap-1 border-b border-border px-4">
      {#each ['upcoming', 'past'] as t (t)}
        <button
          role="tab"
          type="button"
          aria-selected={tab === t}
          class="relative h-9 px-3 text-sm font-semibold {tab === t ? 'text-fg' : 'text-fg-muted hover:text-fg'}"
          onclick={() => {
            navigate('/sittings' + (t === 'past' ? '?when=past' : ''), { replace: true });
          }}
          >{t === 'upcoming' ? 'Upcoming' : 'Past'}{#if tab === t}<span class="absolute right-2 bottom-0 left-2 h-0.5 bg-accent"></span>{/if}</button
        >
      {/each}
    </div>
    <div class="min-h-0 flex-1 overflow-y-auto" role="tabpanel" aria-label="{tab} sittings">
      {#if listState === 'loading'}
        <div class="flex flex-col gap-4 p-4" aria-busy="true" aria-label="Loading sittings">{#each [0, 1, 2, 3] as i (i)}<div class="flex flex-col gap-1.5"><Skeleton w="60%" /><Skeleton w="85%" /></div>{/each}</div>
      {:else if listState === 'error'}
        <EmptyState compact tone="error" title="Could not load sittings" body="The server returned an error. Check that the API is running, then retry.">
          {#snippet action()}<Button onclick={loadList}>Retry</Button>{/snippet}
        </EmptyState>
      {:else if list.length === 0}
        <EmptyState compact title="No sittings scheduled" body="Schedule a sitting to give candidates a window and access codes.">
          {#snippet action()}<Button
              variant="primary"
              icon="plus"
              onclick={() => {
                editing = null;
                sittingOpen = true;
              }}>New sitting</Button
            >{/snippet}
        </EmptyState>
      {:else}
        <ul>
          {#each list as s (s.id)}
            <li>
              <a
                href="/sittings/{s.id}{tab === 'past' ? '?when=past' : ''}"
                data-sitting={s.id}
                aria-current={s.id === sittingId ? 'true' : undefined}
                class="relative flex flex-col gap-0.5 border-b border-border px-4 py-3 hover:bg-surface-2 {s.id === sittingId ? 'bg-accent-soft before:absolute before:inset-y-0 before:left-0 before:w-0.5 before:bg-accent' : ''}"
              >
                <span class="flex items-center gap-2"
                  ><span class="flex-1 truncate font-semibold text-fg">{s.name}</span><span class="num text-xs text-fg-muted">{s.seats_used} / {s.capacity}</span></span
                >
                <span class="text-xs text-fg-muted">{windowText(s.opens_at, s.closes_at)}</span>
                <span class="text-xs text-fg-muted">{s.form_name} · {s.duration_minutes} min{s.submitted_count ? ` · ${int(s.submitted_count)} submitted` : ''}</span>
              </a>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  </section>

  <section aria-label="Sitting detail" class="min-h-0 overflow-y-auto bg-bg">
    {#if detailState === 'loading'}
      <div class="flex flex-col gap-4 p-6" aria-busy="true" aria-label="Loading sitting"><Skeleton w="40%" h={24} /><Skeleton w="60%" /><Skeleton h={40} />{#each [0, 1, 2, 3, 4] as i (i)}<Skeleton h={28} />{/each}</div>
    {:else if detailState === 'error'}
      <EmptyState tone="error" title="Could not load sittings" body="The server returned an error. Check that the API is running, then retry.">
        {#snippet action()}<Button onclick={() => sittingId !== null && loadDetail(sittingId)}>Retry</Button>{/snippet}
      </EmptyState>
    {:else if detail}
      <div class="flex flex-col gap-5 p-6">
        <header class="flex flex-wrap items-start gap-3">
          <div class="min-w-0 flex-1">
            <h2 class="font-display text-2xl font-semibold text-fg">{detail.name}</h2>
            <p class="mt-1 text-sm text-fg-muted">
              <a href="/forms/{detail.form_id}" class="font-semibold text-accent-fg hover:underline">{detail.form_name}</a> · {windowText(detail.opens_at, detail.closes_at)} · {detail.duration_minutes} minutes
            </p>
          </div>
          <Button
            icon="edit"
            onclick={() => {
              editing = detail;
              sittingOpen = true;
            }}>Edit sitting</Button
          >
          <Button icon="play" onclick={() => (simOpen = true)}>Simulate candidates</Button>
          <Button variant="primary" icon="plus" kbd="n" onclick={() => (addOpen = true)} aria-keyshortcuts="n">Add candidate</Button>
        </header>
        <div class="grid grid-cols-4 gap-3">
          <div class="col-span-2 rounded-md border border-border bg-surface px-4 py-3">
            <div class="flex items-baseline justify-between"><span class="caps">Seats</span><span class="num text-lg font-semibold text-fg">{detail.seats_used} / {detail.capacity}</span></div>
            <div
              role="meter"
              aria-label="Seats used"
              aria-valuenow={detail.seats_used}
              aria-valuemin={0}
              aria-valuemax={detail.capacity}
              aria-valuetext="{detail.seats_used} of {detail.capacity} seats used"
              class="mt-2 h-2 rounded-xs bg-surface-3"
            >
              <div class="h-full rounded-xs {seatPct >= 100 ? 'bg-warning' : 'bg-accent'}" style="width: {seatPct}%"></div>
            </div>
          </div>
          <div class="rounded-md border border-border bg-surface px-4 py-3"><span class="caps">Submitted</span><p class="num mt-1 text-lg font-semibold text-fg">{int(detail.submitted_count)}</p></div>
          <div class="rounded-md border border-border bg-surface px-4 py-3"><span class="caps">Simulated</span><p class="num mt-1 text-lg font-semibold text-fg">{int(detail.simulated_count)}</p></div>
        </div>
        <div class="overflow-hidden rounded-md border border-border bg-surface" data-roster>
          <div class="flex items-center gap-2 border-b border-border px-4 py-2.5">
            <h3 class="text-sm font-semibold text-fg">Roster</h3>
            <span class="text-xs text-fg-muted">{detail.candidates.length} registered · <kbd class="font-mono">x</kbd> remove · <kbd class="font-mono">c</kbd> copy code</span>
          </div>
          <Table bind:this={roster} label="Candidate roster" testid="roster" rows={detail.candidates} {columns} rowKey={(c) => c.id} bind:selected={rosterSel}>
            {#snippet cell(c, col)}
              {#if col.key === 'name'}<span class="font-medium text-fg">{c.name}</span>
              {:else if col.key === 'email'}<span class="text-fg-muted">{c.email}</span>
              {:else if col.key === 'code'}<span class="inline-flex items-center gap-1"
                  ><span class="num text-fg">{c.access_code}</span><IconButton icon="copy" size="xs" label="Copy access code {c.access_code}" tabindex={-1} onclick={() => copy(c.access_code)} /></span
                >
              {:else if col.key === 'acc'}{#if c.accommodation > 1}<StatusChip tone="info" icon="clock">{multiplierText(c.accommodation)}</StatusChip>{:else}<span class="text-fg-subtle">Standard</span>{/if}
              {:else if col.key === 'status'}<span title={c.submitted_at ? `Submitted ${dateTime(c.submitted_at)}` : c.started_at ? `Started ${dateTime(c.started_at)}` : undefined}><ItemStatus status={c.attempt_status} /></span>
              {:else if col.key === 'actions'}<IconButton
                  icon="trash"
                  tone="danger"
                  size="xs"
                  tabindex={-1}
                  label="Remove {c.name}"
                  disabled={c.attempt_status === 'submitted'}
                  onclick={() => (removeTarget = c)}
                />
              {/if}
            {/snippet}
            {#snippet empty()}
              <EmptyState compact title="No candidates registered" body="Add candidates to generate their access codes.">
                {#snippet action()}<Button variant="primary" icon="plus" onclick={() => (addOpen = true)}>Add candidate</Button>{/snippet}
              </EmptyState>
            {/snippet}
          </Table>
        </div>
      </div>
    {:else if listState === 'ready' && list.length > 0}
      <p class="p-6 text-sm text-fg-muted">Select a sitting.</p>
    {/if}
  </section>
</div>

<SittingDrawer
  bind:open={sittingOpen}
  sitting={editing}
  onsaved={(s) => {
    detail = s;
    detailState = 'ready';
    if (!list.some((x) => x.id === s.id)) void loadList();
    else refreshSummary(s);
    navigate(`/sittings/${s.id}${tab === 'past' ? '?when=past' : ''}`);
  }}
/>

<Drawer open={addOpen} title="Add candidate" onclose={() => (addOpen = false)} testid="add-candidate">
  {#snippet subtitle()}{detail?.name}{/snippet}
  <form id="add-cand" class="flex flex-col gap-4" onsubmit={addCandidate} novalidate>
    <Input label="Name" bind:value={cName} error={cErrors.name} autocomplete="off" data-autofocus />
    <Input label="Email" type="email" bind:value={cEmail} error={cErrors.email} autocomplete="off" />
    <Select label="Time accommodation" options={accOptions} bind:value={cAcc} />
    <p class="text-xs text-fg-muted">An access code in the form PLX-XXXX-XXXX is generated and copied to your clipboard.</p>
  </form>
  {#snippet footer()}
    <span class="flex-1"></span>
    <Button variant="ghost" onclick={() => (addOpen = false)}>Cancel</Button>
    <Button variant="primary" type="submit" form="add-cand" loading={adding}>Add candidate</Button>
  {/snippet}
</Drawer>

<Modal open={!!removeTarget} title="Remove {removeTarget?.name}?" onclose={() => (removeTarget = null)}>
  Their access code stops working immediately.
  {#snippet actions()}
    <Button data-autofocus onclick={() => (removeTarget = null)}>Cancel</Button>
    <Button variant="danger" loading={removing} onclick={removeCandidate}>Remove candidate</Button>
  {/snippet}
</Modal>

<Modal open={simOpen} title="Simulate candidates" onclose={() => (simOpen = false)}>
  <form id="sim-form" onsubmit={simulate} class="flex flex-col gap-3">
    <p>Demo only. Seeded simulated candidates answer {detail?.form_name ?? 'the form'} and submit, so Results has data. Same seed, same answers.</p>
    <div class="grid grid-cols-2 gap-3">
      <Input label="Candidates" type="number" min="1" max="2000" bind:value={simN} mono data-autofocus />
      <Input label="Seed (optional)" type="number" bind:value={simSeed} mono placeholder="sitting id" />
    </div>
  </form>
  {#snippet actions()}
    <Button onclick={() => (simOpen = false)}>Cancel</Button>
    <Button variant="primary" type="submit" form="sim-form" loading={simulating}><Icon name="play" />Simulate {simN} candidates</Button>
  {/snippet}
</Modal>
