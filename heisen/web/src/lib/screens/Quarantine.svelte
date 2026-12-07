<script lang="ts">
  import { untrack } from 'svelte';
  import { api, unwrap, ApiError, type S } from '../api/client';
  import { session } from '../state/session.svelte';
  import { router } from '../state/router.svelte';
  import { toasts } from '../state/toasts.svelte';
  import { onKeys } from '../state/keys.svelte';
  import { PolicySim } from '../state/policy.svelte';
  import { relative, shortDate, daysUntil, plural } from '../format';
  import StateBlock from '../ui/StateBlock.svelte';
  import SkeletonRows from '../ui/SkeletonRows.svelte';
  import Button from '../ui/Button.svelte';
  import Modal from '../ui/Modal.svelte';
  import Drawer from '../ui/Drawer.svelte';
  import Avatar from '../ui/Avatar.svelte';
  import ExtendDrawer from '../ui/ExtendDrawer.svelte';
  import PolicySimulator from './PolicySimulator.svelte';
  import ApplyPolicyModal from './ApplyPolicyModal.svelte';

  type Tab = S['QuarantineState'];
  const TABS: { v: Tab; label: string; tone: string | null }[] = [
    { v: 'active', label: 'Active', tone: null },
    { v: 'expiring', label: 'Expiring ≤ 3 days', tone: 'flaky' },
    { v: 'expired', label: 'Expired', tone: 'fail' },
  ];
  const initial = router.query.get('tab');
  let tab = $state<Tab>(initial === 'expiring' || initial === 'expired' ? initial : 'active');
  let data = $state<S['QuarantineList'] | null>(null);
  let loading = $state(true);
  let error = $state<unknown>(null);
  let selected = $state<number[]>([]);
  let focus = $state(0);
  let extendFor = $state<S['Quarantine'][] | null>(null);
  let releaseFor = $state<S['Quarantine'][] | null>(null);
  let releasing = $state(false);
  let policyOpen = $state(false);
  let applyOpen = $state(false);
  let body = $state<HTMLElement>();

  let seq = 0;
  async function load() {
    const my = ++seq;
    loading = true;
    error = null;
    try {
      const r = await unwrap(
        api.GET('/api/v1/projects/{p}/quarantines', {
          params: { path: { p: session.slug }, query: { state: tab } },
        }),
      );
      if (my !== seq) return;
      data = r;
      selected = selected.filter((id) => r.items.some((q) => q.id === id));
    } catch (e) {
      if (my === seq) error = e;
    } finally {
      if (my === seq) loading = false;
    }
  }
  $effect(() => {
    void tab;
    untrack(() => {
      router.setQuery({ tab: tab === 'active' ? null : tab });
      selected = [];
      focus = 0;
      void load();
    });
  });

  // Unowned (policy-created, owner NULL) first, then soonest expiry.
  const items = $derived(
    [...(data?.items ?? [])].sort(
      (a, b) =>
        Number(a.owner != null) - Number(b.owner != null) ||
        new Date(a.expires_at).getTime() - new Date(b.expires_at).getTime(),
    ),
  );
  const counts = $derived(data?.counts ?? { active: 0, expiring: 0, expired: 0 });
  const allEmpty = $derived(data != null && counts.active + counts.expiring + counts.expired === 0);
  const allSel = $derived(items.length > 0 && selected.length === items.length);

  async function release(list: S['Quarantine'][]) {
    releasing = true;
    try {
      const r = await unwrap(
        api.POST('/api/v1/projects/{p}/quarantines/release', {
          params: { path: { p: session.slug } },
          body: { ids: list.map((q) => q.id) },
        }),
      );
      releaseFor = null;
      const restorable = list.filter((q) => q.owner && daysUntil(q.expires_at) > 0);
      toasts.push(`Released ${plural(r.released, 'test')}.`, {
        undo:
          restorable.length === list.length
            ? async () => {
                try {
                  for (const q of restorable) {
                    await unwrap(
                      api.POST('/api/v1/projects/{p}/quarantines', {
                        params: { path: { p: session.slug } },
                        body: {
                          test_ids: [q.test.id],
                          owner: q.owner!,
                          reason: q.reason,
                          expires_at: q.expires_at,
                        },
                      }),
                    );
                  }
                  toasts.push(`Restored ${plural(restorable.length, 'quarantine')}.`);
                  void load();
                } catch {
                  toasts.error("Couldn't undo the release.");
                }
              }
            : undefined,
      });
      selected = [];
      void load();
    } catch (e) {
      toasts.error(
        e instanceof ApiError && e.problem?.detail ? e.problem.detail : "Couldn't release. Retry.",
      );
    } finally {
      releasing = false;
    }
  }
  const sel = $derived(items.filter((q) => selected.includes(q.id)));
  function toggle(id: number) {
    selected = selected.includes(id) ? selected.filter((x) => x !== id) : [...selected, id];
  }
  function focusRow(i: number) {
    if (!items.length) return;
    focus = Math.max(0, Math.min(items.length - 1, i));
    queueMicrotask(() => body?.querySelector<HTMLElement>(`[data-i="${focus}"]`)?.focus());
  }
  $effect(() =>
    onKeys((e) => {
      const q = items[focus];
      if (e.key === 'j') {
        focusRow(focus + 1);
        return true;
      }
      if (e.key === 'k') {
        focusRow(focus - 1);
        return true;
      }
      if (e.key === 'x' && q) {
        toggle(q.id);
        return true;
      }
      if (e.key === 'e' && q) {
        extendFor = sel.length ? sel : [q];
        return true;
      }
      if (e.key === 'r' && q) {
        releaseFor = sel.length ? sel : [q];
        return true;
      }
      if (e.key === 'Enter' && q && (e.target as HTMLElement).closest('[data-i]')) {
        router.navigate(`/tests/${q.test.id}`);
        return true;
      }
    }),
  );
  function tabKey(e: KeyboardEvent) {
    const i = TABS.findIndex((t) => t.v === tab);
    const n = e.key === 'ArrowRight' ? (i + 1) % 3 : e.key === 'ArrowLeft' ? (i + 2) % 3 : -1;
    if (n < 0) return;
    e.preventDefault();
    tab = TABS[n].v;
    queueMicrotask(() => document.getElementById(`qt-${TABS[n].v}`)?.focus());
  }
  function expiryTone(q: S['Quarantine']) {
    const d = daysUntil(q.expires_at);
    return d < 0 ? 'tx-fail' : d <= 3 ? 'tx-flaky' : '';
  }

  // Apply policy drawer: same simulator, loaded lazily.
  let sim = $state<PolicySim | null>(null);
  function openPolicy() {
    if (!sim) {
      const s = new PolicySim(() => session.slug);
      sim = s;
      void s.init();
    }
    policyOpen = true;
  }
  $effect(() => {
    const s = sim;
    if (!s || !s.ready) return;
    void s.draft;
    untrack(() => s.schedule());
  });
  $effect(() => () => sim?.dispose());
</script>

<div class="page">
  <header class="page-h">
    <div>
      <h1>Quarantine</h1>
      <p class="sub mt-0.5">Quarantined tests may fail without blocking merges. Every one expires.</p>
    </div>
    <Button variant="primary" onclick={openPolicy}>Apply policy…</Button>
  </header>

  <div class="tabs mb-3" role="tablist" aria-label="Quarantine state" tabindex="-1" onkeydown={tabKey}>
    {#each TABS as t (t.v)}
      <button
        role="tab"
        id="qt-{t.v}"
        aria-selected={tab === t.v}
        aria-controls="qpanel"
        tabindex={tab === t.v ? 0 : -1}
        onclick={() => (tab = t.v)}
      >
        {t.label}
        <span
          class="mono cnt"
          style={t.tone && counts[t.v] ? `color:var(--s-${t.tone});background:var(--h-${t.tone}-soft)` : ''}
        >
          {counts[t.v]}
        </span>
      </button>
    {/each}
  </div>

  <div id="qpanel" role="tabpanel" aria-labelledby="qt-{tab}" class="card overflow-hidden">
    {#if tab === 'expired' && items.length > 0}
      <p class="border-b border-border px-4 py-2.5 text-sm" style="background:var(--h-fail-soft)" role="note">
        These tests are back on the critical path. Extend with a reason or fix them.
      </p>
    {/if}
    {#if selected.length}
      <div class="flex flex-wrap items-center gap-2 border-b border-border bg-accent-soft px-4 py-2 text-sm">
        <span>{selected.length} selected</span>
        <Button size="sm" onclick={() => (extendFor = sel)}>Extend…</Button>
        <Button size="sm" variant="danger" onclick={() => (releaseFor = sel)}>Release</Button>
        <Button size="sm" variant="ghost" onclick={() => (selected = [])}>Clear</Button>
      </div>
    {/if}

    {#if loading && !data}
      <SkeletonRows rows={8} cols={6} />
    {:else if error}
      <StateBlock
        title="Couldn't load quarantines."
        body="The API didn't answer. Check that the Heisen server is running, then retry."
        {error}
        onretry={load}
      />
    {:else if allEmpty}
      <StateBlock
        title="No quarantines."
        body="Nothing is hiding failures. Quarantine a flaky test from its page, or simulate a policy on Overview."
      >
        {#snippet actions()}<a class="btn btn-primary" href="/">Open Overview</a>{/snippet}
      </StateBlock>
    {:else if items.length === 0}
      <StateBlock
        compact
        title={tab === 'expiring'
          ? 'Nothing expiring in the next 3 days.'
          : tab === 'expired'
            ? 'No expired quarantines.'
            : 'No active quarantines.'}
      />
    {:else}
      <div class="overflow-x-auto" class:opacity-60={loading}>
        <table class="tbl qt">
          <caption class="sr-only">{TABS.find((t) => t.v === tab)?.label} quarantines, unowned first</caption>
          <thead>
            <tr>
              <th scope="col" class="w-8">
                <input
                  type="checkbox"
                  aria-label="Select all"
                  checked={allSel}
                  onchange={() => (selected = allSel ? [] : items.map((q) => q.id))}
                />
              </th>
              <th scope="col">Test</th>
              <th scope="col">Owner</th>
              <th scope="col">Reason</th>
              <th scope="col">Created by</th>
              <th scope="col">Created</th>
              <th scope="col">Expires</th>
              <th scope="col"><span class="sr-only">Actions</span></th>
            </tr>
          </thead>
          <tbody bind:this={body}>
            {#each items as q, i (q.id)}
              <tr
                data-i={i}
                tabindex={focus === i ? 0 : -1}
                onfocus={() => (focus = i)}
                aria-selected={selected.includes(q.id)}
                class:is-active={focus === i}
              >
                <td class="ck">
                  <input
                    type="checkbox"
                    aria-label="Select {q.test.name}"
                    checked={selected.includes(q.id)}
                    onchange={() => toggle(q.id)}
                  />
                </td>
                <td class="name max-w-[280px] truncate">
                  <a class="hover:underline" href="/tests/{q.test.id}">
                    <span class="mono text-xs text-muted">{q.test.suite}</span>
                    {q.test.name}
                  </a>
                </td>
                <td class="ow">
                  {#if q.owner}
                    <span class="inline-flex items-center gap-1.5"><Avatar name={q.owner} />{q.owner}</span>
                  {:else}
                    <span class="badge" style="background:var(--h-flaky-soft);color:var(--s-flaky)">
                      needs owner
                    </span>
                  {/if}
                </td>
                <td class="rs max-w-[180px] truncate text-muted" title={q.reason}>{q.reason}</td>
                <td class="src">
                  <span class="chip">{q.source}</span>{#if q.created_by}<span
                      class="ml-1.5 text-xs text-muted"
                    >
                      {q.created_by.display_name}
                    </span>{/if}
                </td>
                <td class="cr text-muted"><time datetime={q.created_at}>{shortDate(q.created_at)}</time></td>
                <td class="ex {expiryTone(q)}">
                  <time datetime={q.expires_at}>{relative(q.expires_at)} · {shortDate(q.expires_at)}</time>
                </td>
                <td class="act r">
                  <span class="inline-flex gap-1.5">
                    <Button size="sm" onclick={() => (extendFor = [q])}>Extend</Button>
                    <Button size="sm" variant="danger" onclick={() => (releaseFor = [q])}>Release</Button>
                  </span>
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </div>
  <p class="mt-3 text-xs text-muted max-sm:hidden">
    <kbd class="kbd">j</kbd>/<kbd class="kbd">k</kbd> move · <kbd class="kbd">x</kbd> select ·
    <kbd class="kbd">e</kbd>
    extend ·
    <kbd class="kbd">r</kbd> release · <kbd class="kbd">←</kbd><kbd class="kbd">→</kbd> tabs
  </p>
</div>

<ExtendDrawer
  open={extendFor != null}
  ids={extendFor?.map((q) => q.id) ?? []}
  label={extendFor?.length === 1 ? extendFor[0].test.name : `${extendFor?.length ?? 0} quarantines`}
  current={extendFor ?? []}
  onclose={() => (extendFor = null)}
  ondone={() => {
    selected = [];
    void load();
  }}
/>
<Modal
  open={releaseFor != null}
  title={releaseFor?.length === 1
    ? 'Release from quarantine?'
    : `Release ${releaseFor?.length ?? 0} tests from quarantine?`}
  onclose={() => (releaseFor = null)}
>
  {releaseFor?.length === 1 ? 'This test will block merges again.' : 'These tests will block merges again.'}
  {#snippet actions()}
    <Button variant="ghost" onclick={() => (releaseFor = null)}>Cancel</Button>
    <Button variant="danger" loading={releasing} onclick={() => releaseFor && release(releaseFor)}>
      Release
    </Button>
  {/snippet}
</Modal>

{#if sim}
  <Drawer open={policyOpen} title="Apply policy" onclose={() => (policyOpen = false)} width={420}>
    {#snippet subtitle()}Thresholds are a draft until you apply them. Applying creates policy quarantines
      once.{/snippet}
    <div class="-mx-5 -my-4">
      <PolicySimulator {sim} idPrefix="qsim" />
    </div>
    {#snippet footer()}
      <Button variant="primary" disabled={!sim?.result} onclick={() => (applyOpen = true)}>
        Quarantine {plural(sim?.result?.changes.filter((c) => c.change === 'in').length ?? 0, 'test')} for {sim
          ?.saved?.expires_in_days ?? 14} days
      </Button>
      <Button variant="ghost" onclick={() => sim?.reset()}>Reset</Button>
    {/snippet}
  </Drawer>
  <ApplyPolicyModal
    open={applyOpen}
    {sim}
    onclose={() => (applyOpen = false)}
    ondone={() => {
      policyOpen = false;
      void load();
    }}
  />
{/if}

<style>
  .tabs {
    display: flex;
    gap: 4px;
    border-bottom: 1px solid var(--h-border);
    overflow-x: auto;
  }
  .tabs button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 36px;
    padding: 0 12px;
    font-size: 13px;
    color: var(--s-muted);
    border-bottom: 2px solid transparent;
    margin-bottom: -1px;
    white-space: nowrap;
  }
  .tabs button[aria-selected='true'] {
    color: var(--h-text);
    border-bottom-color: var(--h-accent);
    font-weight: 500;
  }
  .cnt {
    font-size: 11px;
    padding: 0 5px;
    border-radius: 3px;
    background: var(--h-surface-3);
  }
  .qt tbody tr {
    outline: none;
  }
  .qt tbody tr:focus-visible {
    box-shadow: inset 0 0 0 2px var(--h-focus);
  }
  @media (max-width: 639.98px) {
    .tabs {
      border: 1px solid var(--h-border-strong);
      border-radius: 8px;
      padding: 2px;
    }
    .tabs button {
      height: 40px;
      border-bottom: 0;
      border-radius: 6px;
      margin: 0;
    }
    .tabs button[aria-selected='true'] {
      background: var(--h-surface-3);
    }
    .qt,
    .qt tbody {
      display: block;
    }
    .qt thead {
      display: none;
    }
    .qt tbody tr {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr);
      gap: 4px 10px;
      padding: 12px 14px;
      border-bottom: 1px solid var(--h-border);
    }
    .qt td {
      display: block;
      height: auto;
      padding: 0;
      border: 0;
      white-space: normal;
      text-align: left;
    }
    .qt td:not(.ck) {
      grid-column: 2;
    }
    .qt .ck {
      grid-column: 1;
      grid-row: 1 / span 5;
    }
    .qt .act {
      grid-column: 1 / -1;
    }
    .qt .name {
      max-width: none;
      white-space: normal;
    }
    .qt .rs {
      max-width: none;
    }
    .qt .cr {
      display: none;
    }
    .qt .act > span {
      display: grid;
      grid-template-columns: 1fr 1fr;
      width: 100%;
      margin-top: 6px;
    }
  }
</style>
