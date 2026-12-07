<script lang="ts">
  import { untrack } from 'svelte';
  import { api, unwrap, type S } from '../api/client';
  import { session } from '../state/session.svelte';
  import { router } from '../state/router.svelte';
  import { ui } from '../state/ui.svelte';
  import { toasts } from '../state/toasts.svelte';
  import { onKeys } from '../state/keys.svelte';
  import { num, sha7, duration, relative, dateTime } from '../format';
  import StatusBadge from '../ui/StatusBadge.svelte';
  import StateBlock from '../ui/StateBlock.svelte';
  import SkeletonRows from '../ui/SkeletonRows.svelte';
  import Button from '../ui/Button.svelte';
  import Icon from '../ui/Icon.svelte';
  import IngestSetup from './IngestSetup.svelte';

  let items = $state<S['Run'][]>([]);
  let total = $state<number | null>(null);
  let nextOffset = $state<number | null>(null);
  let loading = $state(true);
  let more = $state(false);
  let error = $state<unknown>(null);
  let project = $state<S['Project'] | null>(null);
  let branch = $state(router.query.get('branch') ?? '');
  let applied = $state(router.query.get('branch') ?? '');
  let focus = $state(0);
  let body = $state<HTMLTableSectionElement>();

  async function load() {
    loading = true;
    error = null;
    try {
      const r = await unwrap(
        api.GET('/api/v1/projects/{p}/runs', {
          params: { path: { p: session.slug }, query: { branch: applied || undefined, limit: 100 } },
        }),
      );
      items = r.items;
      total = r.total;
      nextOffset = r.next_offset;
      if (r.total === 0 && !applied && !project) {
        project = await unwrap(
          api.GET('/api/v1/projects/{p}', { params: { path: { p: session.slug } } }),
        ).catch(() => null);
      }
    } catch (e) {
      error = e;
    } finally {
      loading = false;
    }
  }
  async function loadMore() {
    if (nextOffset == null) return;
    more = true;
    try {
      const r = await unwrap(
        api.GET('/api/v1/projects/{p}/runs', {
          params: {
            path: { p: session.slug },
            query: { branch: applied || undefined, offset: nextOffset, limit: 100 },
          },
        }),
      );
      items = [...items, ...r.items];
      nextOffset = r.next_offset;
    } catch {
      toasts.error("Couldn't load more runs.");
    } finally {
      more = false;
    }
  }
  $effect(() => {
    void applied;
    untrack(() => {
      router.setQuery({ branch: applied || null });
      void load();
    });
  });
  let t: ReturnType<typeof setTimeout>;
  $effect(() => {
    const b = branch;
    clearTimeout(t);
    t = setTimeout(() => (applied = b.trim()), 250);
    return () => clearTimeout(t);
  });

  function focusRow(i: number) {
    if (!items.length) return;
    focus = Math.max(0, Math.min(items.length - 1, i));
    queueMicrotask(() => body?.querySelector<HTMLElement>(`tr[data-i="${focus}"]`)?.focus());
  }
  function openRun(i: number) {
    const r = items[i];
    if (r) ui.openRun(r.id);
  }
  async function copySha(i: number) {
    const r = items[i];
    if (!r) return;
    try {
      await navigator.clipboard.writeText(r.sha);
      toasts.push(`Copied ${sha7(r.sha)}.`);
    } catch {
      toasts.error("Couldn't copy to the clipboard.");
    }
  }
  $effect(() =>
    onKeys((e) => {
      if (e.key === 'j') {
        focusRow(focus + 1);
        return true;
      }
      if (e.key === 'k') {
        focusRow(focus - 1);
        return true;
      }
      if (e.key === 'Enter' && (e.target as HTMLElement).closest('tr[data-i]')) {
        openRun(focus);
        return true;
      }
      if (e.key === 'c') {
        void copySha(focus);
        return true;
      }
    }),
  );
</script>

<div class="page">
  <header class="page-h">
    <div>
      <h1>Runs</h1>
      <p class="sub mt-0.5">CI runs as Heisen received them. Retries are attempts of the same run.</p>
    </div>
    {#if total !== 0 || applied}
      <div class="relative w-full sm:w-64">
        <span class="pointer-events-none absolute inset-y-0 left-2.5 grid place-items-center text-muted">
          <Icon name="search" size={14} />
        </span>
        <input
          class="input pl-8"
          type="search"
          placeholder="Filter by branch"
          aria-label="Filter by branch (press /)"
          data-search
          bind:value={branch}
        />
      </div>
    {/if}
  </header>

  <div class="card overflow-hidden">
    {#if loading && !items.length && total == null}
      <SkeletonRows rows={10} cols={7} />
    {:else if error}
      <StateBlock
        title="Couldn't load runs."
        body="The API didn't answer. Check that the Heisen server is running, then retry."
        {error}
        onretry={load}
      />
    {:else if total === 0 && !applied}
      <IngestSetup {project} onfirst={load} />
    {:else if items.length === 0}
      <StateBlock title="No runs on this branch." body="Check the branch name; it matches exactly.">
        {#snippet actions()}<Button onclick={() => (branch = '')}>Clear filter</Button>{/snippet}
      </StateBlock>
    {:else}
      <div class="overflow-x-auto" class:opacity-60={loading}>
        <table class="tbl runs">
          <caption class="sr-only">CI runs, newest first. Press Enter on a row to open it.</caption>
          <thead>
            <tr>
              <th scope="col">SHA</th>
              <th scope="col">Branch</th>
              <th scope="col">Status</th>
              <th scope="col" class="r">Tests</th>
              <th scope="col" class="r">Failures</th>
              <th scope="col" class="r">Retries</th>
              <th scope="col" class="r">Duration</th>
              <th scope="col">Started</th>
            </tr>
          </thead>
          <tbody bind:this={body}>
            {#each items as r, i (r.id)}
              <tr
                data-i={i}
                tabindex={focus === i ? 0 : -1}
                class:is-active={focus === i && ui.runId === r.id}
                onclick={() => {
                  focus = i;
                  openRun(i);
                }}
                onfocus={() => (focus = i)}
                aria-label="Run {sha7(r.sha)} on {r.branch}, {r.status.replace(/_/g, ' ')}"
              >
                <td class="mono sha">{sha7(r.sha)}</td>
                <td class="br max-w-[260px] truncate">{r.branch}</td>
                <td class="st"><StatusBadge status={r.status} /></td>
                <td class="r mono tn">{num(r.tests)}</td>
                <td class="r mono fl" class:tx-fail={r.failures > 0}>
                  {num(r.failures)}<span class="sm:hidden">&nbsp;failed</span>
                </td>
                <td class="r mono rt">{num(r.retries)}</td>
                <td class="r mono du">{duration(r.duration_ms)}</td>
                <td class="text-muted when" title={dateTime(r.started_at)}>{relative(r.started_at)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      {#if nextOffset != null}
        <div class="border-t border-border p-3 text-center">
          <Button loading={more} onclick={loadMore}>
            Load more · {num((total ?? 0) - items.length)} left
          </Button>
        </div>
      {/if}
    {/if}
  </div>
</div>

<style>
  .runs tbody tr {
    cursor: pointer;
    outline: none;
  }
  .runs tbody tr:focus-visible {
    box-shadow: inset 0 0 0 2px var(--h-focus);
  }
  @media (max-width: 639.98px) {
    .runs,
    .runs tbody {
      display: block;
    }
    .runs thead {
      display: none;
    }
    .runs tbody tr {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 4px 10px;
      padding: 10px 14px;
      border-bottom: 1px solid var(--h-border);
    }
    .runs td {
      display: block;
      height: auto;
      padding: 0;
      border: 0;
      text-align: left;
    }
    .runs .br {
      flex: 1 1 calc(100% - 100px);
      min-width: 0;
    }
    .runs .when {
      margin-left: auto;
      font-size: 12px;
    }
    .runs .st {
      order: 3;
    }
    .runs .fl,
    .runs .du {
      order: 4;
    }
    .runs .when {
      order: 5;
    }
    .runs .tn,
    .runs .rt {
      display: none;
    }
  }
</style>
