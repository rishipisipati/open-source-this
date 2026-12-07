<script lang="ts">
  import { api, unwrap, ApiError, type S } from '../api/client';
  import { session } from '../state/session.svelte';
  import { router } from '../state/router.svelte';
  import { ui } from '../state/ui.svelte';
  import { toasts } from '../state/toasts.svelte';
  import { onKeys } from '../state/keys.svelte';
  import { num, duration, dateTime, relative, shortDate, sha7, daysUntil } from '../format';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import QuarantineBadge from '../ui/QuarantineBadge.svelte';
  import WilsonCI from '../ui/WilsonCI.svelte';
  import HistoryStrip from '../ui/HistoryStrip.svelte';
  import EvidenceCard from '../ui/EvidenceCard.svelte';
  import StateBlock from '../ui/StateBlock.svelte';
  import Button from '../ui/Button.svelte';
  import Modal from '../ui/Modal.svelte';
  import ExtendDrawer from '../ui/ExtendDrawer.svelte';
  import OwnerOptions from '../ui/OwnerOptions.svelte';
  import Icon from '../ui/Icon.svelte';

  let { id }: { id: number } = $props();

  let test = $state<S['TestDetail'] | null>(null);
  let evidence = $state<S['EvidenceList'] | null>(null);
  let groups = $state<S['FailureGroup'][] | null>(null);
  let error = $state<unknown>(null);
  let showAll = $state(false);
  let expanded = $state<number[]>([]);
  let releaseOpen = $state(false);
  let extendOpen = $state(false);
  let releasing = $state(false);
  let owner = $state('');
  let ownerBusy = $state(false);

  async function load() {
    error = null;
    const params = { path: { p: session.slug, testId: id } };
    try {
      const [t, ev, fg] = await Promise.all([
        unwrap(api.GET('/api/v1/projects/{p}/tests/{testId}', { params })),
        unwrap(api.GET('/api/v1/projects/{p}/tests/{testId}/evidence', { params })),
        unwrap(api.GET('/api/v1/projects/{p}/tests/{testId}/failure-groups', { params })),
      ]);
      test = t;
      evidence = ev;
      groups = fg.items;
      owner = t.owner ?? '';
    } catch (e) {
      error = e;
    }
  }
  void load();

  const q = $derived(test?.quarantine && test.quarantine.state !== 'expired' ? test.quarantine : null);
  const expiredQ = $derived(test?.quarantine?.state === 'expired' ? test.quarantine : null);

  function quarantine() {
    if (!test) return;
    if (q) {
      extendOpen = true;
      return;
    }
    ui.quarantine = { ids: [test.id], label: test.name, owner: test.owner, onDone: load };
  }
  async function release() {
    if (!test?.quarantine) return;
    releasing = true;
    const prev = test.quarantine;
    try {
      await unwrap(
        api.POST('/api/v1/projects/{p}/quarantines/release', {
          params: { path: { p: session.slug } },
          body: { ids: [prev.id] },
        }),
      );
      releaseOpen = false;
      toasts.push(`Released ${test.name}.`, {
        undo:
          prev.owner && daysUntil(prev.expires_at) > 0
            ? async () => {
                try {
                  await unwrap(
                    api.POST('/api/v1/projects/{p}/quarantines', {
                      params: { path: { p: session.slug } },
                      body: {
                        test_ids: [prev.test.id],
                        owner: prev.owner!,
                        reason: prev.reason,
                        expires_at: prev.expires_at,
                      },
                    }),
                  );
                  toasts.push(`Quarantined ${prev.test.name} again until ${shortDate(prev.expires_at)}.`);
                  void load();
                } catch {
                  toasts.error("Couldn't undo the release.");
                }
              }
            : undefined,
      });
      void load();
    } catch (e) {
      toasts.error(
        e instanceof ApiError && e.problem?.detail ? e.problem.detail : "Couldn't release. Retry.",
      );
    } finally {
      releasing = false;
    }
  }
  async function saveOwner() {
    if (!test) return;
    const v = owner.trim();
    if ((test.owner ?? '') === v) return;
    ownerBusy = true;
    try {
      await unwrap(
        api.PATCH('/api/v1/projects/{p}/tests/{testId}', {
          params: { path: { p: session.slug, testId: test.id } },
          body: { owner: v || null },
        }),
      );
      test.owner = v || null;
      toasts.push(v ? `Owner set to ${v}.` : 'Owner cleared.');
      ui.facets = null;
    } catch {
      toasts.error("Couldn't save the owner. Retry.");
      owner = test.owner ?? '';
    } finally {
      ownerBusy = false;
    }
  }

  const order = $derived(ui.testOrder);
  const idx = $derived(order.indexOf(id));
  $effect(() =>
    onKeys((e) => {
      if (e.key === 'q') {
        quarantine();
        return true;
      }
      if (e.key === 'e' && q) {
        extendOpen = true;
        return true;
      }
      if (e.key === 'Backspace') {
        router.navigate('/tests');
        return true;
      }
      if (e.key === '[' && idx > 0) {
        router.navigate(`/tests/${order[idx - 1]}`);
        return true;
      }
      if (e.key === ']' && idx >= 0 && idx < order.length - 1) {
        router.navigate(`/tests/${order[idx + 1]}`);
        return true;
      }
    }),
  );
  const shownEvidence = $derived(showAll ? (evidence?.items ?? []) : (evidence?.items ?? []).slice(0, 5));
</script>

<div class="page">
  <nav aria-label="Breadcrumb" class="mb-2 text-xs text-muted">
    <a class="link" href="/tests">Tests</a> <span aria-hidden="true">›</span>
    <span class="mono">{test?.suite ?? '…'}</span>
    {#if idx >= 0}<span class="ml-2 text-muted max-sm:hidden">
        <kbd class="kbd">[</kbd> <kbd class="kbd">]</kbd>
        {idx + 1} of {order.length}
      </span>{/if}
  </nav>

  {#if error}
    <div class="card">
      <StateBlock
        title={error instanceof ApiError && error.status === 404
          ? 'No such test.'
          : "Couldn't load this test."}
        body={error instanceof ApiError && error.status === 404
          ? 'It may have been renamed. Find it again from the list.'
          : "The API didn't answer. Check that the Heisen server is running, then retry."}
        {error}
        onretry={load}
      />
    </div>
  {:else if !test}
    <div aria-busy="true" aria-label="Loading test">
      <div class="sk mb-3 h-7 w-2/3"></div>
      <div class="mb-4 grid grid-cols-5 gap-3 max-lg:grid-cols-3 max-sm:grid-cols-2">
        {#each Array(5) as _, i (i)}<div class="sk h-[70px]"></div>{/each}
      </div>
      <div class="sk mb-3 h-24"></div>
      <div class="sk h-48"></div>
    </div>
  {:else}
    <header class="mb-4">
      <h1 class="text-[22px] leading-7 font-semibold tracking-[-0.01em] break-words">{test.name}</h1>
      <div class="mt-2 flex flex-wrap items-center gap-2">
        <StatusBadge status={test.status} />
        {#if test.quarantine}<QuarantineBadge
            state={test.quarantine.state}
            expiresAt={test.quarantine.expires_at}
          />{/if}
        <span class="text-xs text-muted">window {test.window_days}d · {num(test.stats.runs)} runs</span>
      </div>
    </header>

    <section class="stats mb-4" aria-label="Statistics">
      <div class="st">
        <div class="caps">Flip rate</div>
        <div class="v">
          <WilsonCI
            rate={test.stats.flip_rate}
            low={test.stats.flip_ci_low}
            high={test.stats.flip_ci_high}
            flips={test.stats.flips}
            runs={test.stats.runs}
          />
        </div>
      </div>
      <div class="st">
        <div class="caps">Evidence pairs</div>
        <div class="v mono">{num(test.stats.evidence_pairs)}</div>
      </div>
      <div class="st">
        <div class="caps">First seen</div>
        <div class="v mono">{shortDate(test.first_seen_at)}</div>
      </div>
      <div class="st">
        <div class="caps">Avg duration</div>
        <div class="v mono">{duration(test.stats.avg_duration_ms)}</div>
      </div>
      <div class="st">
        <div class="caps">Re-runs caused</div>
        <div class="v mono">
          {num(test.stats.reruns_caused)}
          <span class="text-xs text-muted">· {duration(test.stats.ci_ms_lost)}</span>
        </div>
      </div>
    </section>

    <div class="cols">
      <div class="min-w-0 space-y-4">
        <section class="card p-4" aria-labelledby="hist-h">
          <h2 id="hist-h" class="mb-3 flex items-center justify-between text-sm font-semibold">
            History <span class="text-xs font-normal text-muted">
              last {Math.min(60, test.history.length)} runs, newest right
            </span>
          </h2>
          {#if test.history.length}<HistoryStrip history={test.history} />{:else}<p
              class="text-sm text-muted"
            >
              No runs in this window.
            </p>{/if}
        </section>

        {#if test.broken}
          <section
            class="rounded-[10px] border px-4 py-3"
            style="border-color:var(--h-broken);background:var(--h-broken-soft)"
            role="note"
          >
            <p class="text-sm text-text">
              <b>Broken, not flaky.</b> Red since <span class="mono">{sha7(test.broken.since_sha)}</span>
              ({dateTime(test.broken.since_at)}),
              {num(test.broken.consecutive_failures)} consecutive failures. No pass on any commit since.
            </p>
            <button
              class="link mt-1 text-sm"
              onclick={() => test?.broken && ui.openRun(test.broken.since_run_id)}
            >
              Open the first failing run
            </button>
          </section>
        {:else}
          <section class="card p-4" aria-labelledby="ev-h">
            <h2 id="ev-h" class="mb-3 flex items-center justify-between text-sm font-semibold">
              Evidence pairs <span class="mono text-xs font-normal text-muted">
                {num(evidence?.total ?? 0)}
              </span>
            </h2>
            {#if !evidence || evidence.items.length === 0}
              <p class="text-sm text-muted">
                No proof of flakiness yet. This test hasn't passed and failed on the same commit, so Heisen
                doesn't call it flaky.
              </p>
            {:else}
              <div class="space-y-3">
                {#each shownEvidence as p, i (p.sha + i)}<EvidenceCard pair={p} />{/each}
              </div>
              {#if evidence.items.length > 5 && !showAll}
                <button class="btn btn-ghost btn-sm mt-3" onclick={() => (showAll = true)}>
                  Show all {evidence.items.length}
                </button>
              {/if}
            {/if}
          </section>
        {/if}

        <section class="card overflow-hidden" aria-labelledby="fg-h">
          <h2 id="fg-h" class="border-b border-border px-4 py-3 text-sm font-semibold">Failure groups</h2>
          {#if !groups || groups.length === 0}
            <p class="px-4 py-4 text-sm text-muted">No failures recorded in this window.</p>
          {:else}
            <ul class="divide-y divide-border">
              {#each groups as g (g.id)}
                {@const open = expanded.includes(g.id)}
                <li>
                  <button
                    class="flex w-full items-start gap-3 px-4 py-2.5 text-left hover:bg-surface-2"
                    aria-expanded={open}
                    aria-controls="fg-{g.id}"
                    onclick={() =>
                      (expanded = open ? expanded.filter((x) => x !== g.id) : [...expanded, g.id])}
                  >
                    <Icon name={open ? 'chevron' : 'right'} size={14} class="mt-0.5 shrink-0 text-muted" />
                    <span class="mono min-w-0 flex-1 text-xs break-words">{g.normalized}</span>
                    <span class="mono shrink-0 text-xs">{g.count}×</span>
                    <span class="shrink-0 text-xs text-muted max-sm:hidden">{relative(g.last_seen_at)}</span>
                  </button>
                  {#if open}
                    <div id="fg-{g.id}" class="px-4 pb-3">
                      <p class="mb-1 text-xs text-muted">Latest: {g.sample_message}</p>
                      <pre class="codeblock">{g.sample_stack}</pre>
                    </div>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </section>
      </div>

      <aside class="side space-y-4" aria-label="Ownership and quarantine">
        <section class="card p-4">
          <div class="field">
            <label for="owner">Owner</label>
            <div class="flex gap-2">
              <input
                id="owner"
                class="input"
                list="owner-options"
                placeholder="unassigned"
                bind:value={owner}
                onkeydown={(e) => e.key === 'Enter' && saveOwner()}
              />
              <Button onclick={saveOwner} loading={ownerBusy} disabled={(test.owner ?? '') === owner.trim()}>
                Save
              </Button>
            </div>
            <OwnerOptions />
            <span class="help">Clear the field to mark it unassigned.</span>
          </div>
        </section>

        <section class="card qpanel p-4" aria-labelledby="qp-h">
          <h2 id="qp-h" class="mb-2 text-sm font-semibold">Quarantine</h2>
          {#if q}
            <dl class="mb-3 space-y-1.5 text-sm">
              <div class="flex justify-between gap-2">
                <dt class="text-muted">Owner</dt>
                <dd>{q.owner ?? 'needs owner'}</dd>
              </div>
              <div class="flex justify-between gap-2">
                <dt class="text-muted">Expires</dt>
                <dd>
                  <time datetime={q.expires_at} class={q.state === 'expiring' ? 'tx-flaky' : ''}>
                    {relative(q.expires_at)} · {shortDate(q.expires_at)}
                  </time>
                </dd>
              </div>
              <div class="flex justify-between gap-2">
                <dt class="text-muted">By</dt>
                <dd><span class="chip">{q.source}</span></dd>
              </div>
            </dl>
            <p class="mb-3 text-sm break-words text-muted">“{q.reason}”</p>
            <div class="actions flex gap-2">
              <Button onclick={() => (extendOpen = true)}>Extend…</Button>
              <Button variant="danger" onclick={() => (releaseOpen = true)}>Release</Button>
            </div>
          {:else}
            {#if expiredQ}
              <p class="mb-2 text-sm" style="color:var(--s-fail)">
                Quarantine expired {relative(expiredQ.expires_at)}. This test blocks merges again.
              </p>
            {:else}
              <p class="mb-3 text-sm text-muted">Not quarantined. Failures block merges.</p>
            {/if}
            <div class="actions flex gap-2">
              {#if expiredQ}
                <Button variant="primary" onclick={() => (extendOpen = true)}>Extend…</Button>
                <Button variant="danger" onclick={() => (releaseOpen = true)}>Release</Button>
              {:else}
                <Button variant="primary" onclick={quarantine}>Quarantine…</Button>
              {/if}
            </div>
          {/if}
        </section>
      </aside>
    </div>
  {/if}
</div>

{#if test?.quarantine}
  <ExtendDrawer
    open={extendOpen}
    ids={[test.quarantine.id]}
    label={test.name}
    current={[{ id: test.quarantine.id, expires_at: test.quarantine.expires_at }]}
    onclose={() => (extendOpen = false)}
    ondone={load}
  />
{/if}
<Modal open={releaseOpen} title="Release from quarantine?" onclose={() => (releaseOpen = false)}>
  This test will block merges again.
  {#snippet actions()}
    <Button variant="ghost" onclick={() => (releaseOpen = false)}>Cancel</Button>
    <Button variant="danger" loading={releasing} onclick={release}>Release</Button>
  {/snippet}
</Modal>

<style>
  .stats {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 10px;
  }
  .st {
    background: var(--h-surface);
    border: 1px solid var(--h-border);
    border-radius: 9px;
    padding: 10px 12px;
    min-width: 0;
  }
  .st .v {
    margin-top: 4px;
    font-size: 17px;
    line-height: 24px;
  }
  .cols {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 320px;
    gap: 14px;
    align-items: start;
  }
  @media (max-width: 1023.98px) {
    .stats {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
    .cols {
      grid-template-columns: minmax(0, 1fr);
    }
  }
  @media (max-width: 639.98px) {
    .stats {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .qpanel .actions {
      position: fixed;
      left: 0;
      right: 0;
      bottom: calc(56px + env(safe-area-inset-bottom));
      z-index: 20;
      padding: 8px 16px;
      background: var(--h-surface);
      border-top: 1px solid var(--h-border);
    }
    .qpanel .actions :global(.btn) {
      flex: 1;
    }
    .page {
      padding-bottom: calc(140px + env(safe-area-inset-bottom));
    }
  }
</style>
