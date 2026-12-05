<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, unwrap, reason, API_BASE } from '../lib/api/client';
  import type { Example, GraphSummary } from '../lib/api/types';
  import { router } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import TopBar from '../lib/components/TopBar.svelte';
  import Button from '../lib/components/Button.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Input from '../lib/components/Input.svelte';
  import GraphCard from '../lib/components/GraphCard.svelte';
  import CommandPalette, { type Command } from '../lib/components/CommandPalette.svelte';

  // ------------------------------------------------------------------ list + search
  let items = $state<GraphSummary[]>([]);
  let nextCursor = $state<string | null>(null);
  let loading = $state(true);
  let loadingMore = $state(false);
  let error = $state<string | null>(null);
  let q = $state(router.query.get('q') ?? '');
  let searchEl: HTMLInputElement | null = $state(null);
  let seq = 0;

  async function load(more = false) {
    const my = ++seq;
    if (more) loadingMore = true;
    else loading = true;
    error = null;
    try {
      const r = await unwrap(
        api.GET('/api/graphs', { params: { query: { q: q.trim() || undefined, limit: 60, cursor: more ? (nextCursor ?? undefined) : undefined } } }),
      );
      if (my !== seq) return;
      items = more ? [...items, ...r.items] : r.items;
      nextCursor = r.next_cursor ?? null;
    } catch (e) {
      if (my === seq) error = reason(e);
    } finally {
      if (my === seq) {
        loading = false;
        loadingMore = false;
      }
    }
  }
  let searchTimer: ReturnType<typeof setTimeout> | undefined;
  function onsearch() {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      router.setQuery({ q: q.trim() || null });
      void load();
    }, 200);
  }
  function clearSearch() {
    q = '';
    router.setQuery({ q: null });
    void load();
    searchEl?.focus();
  }

  // ------------------------------------------------------------------ examples
  let examples = $state<Example[]>([]);
  let examplesError = $state(false);
  async function loadExamples() {
    try {
      examples = await unwrap(api.GET('/api/examples'));
      examplesError = false;
    } catch {
      examplesError = true;
    }
  }

  // ------------------------------------------------------------------ actions
  let creating = $state(false);
  async function create(body: { title?: string; state?: Example['state']; sample?: boolean } = {}) {
    if (creating) return;
    creating = true;
    try {
      const g = await unwrap(api.POST('/api/graphs', { body: { title: body.title ?? 'Untitled graph', ...body } }));
      router.go(`/g/${g.id}`);
    } catch (e) {
      toasts.error(`Could not create the graph. ${reason(e)}`);
    } finally {
      creating = false;
    }
  }
  async function duplicate(g: GraphSummary) {
    try {
      const c = await unwrap(api.POST('/api/graphs/{id}/duplicate', { params: { path: { id: g.id } } }));
      items = [{ ...c, expression_count: c.state.expressions.length }, ...items];
      toasts.success(`Duplicated "${g.title}"`);
    } catch (e) {
      toasts.error(`Could not duplicate. ${reason(e)}`);
    }
  }

  // rename
  let renaming = $state<GraphSummary | null>(null);
  let renameTo = $state('');
  let renameBusy = $state(false);
  async function rename(e?: SubmitEvent) {
    e?.preventDefault();
    const g = renaming;
    const t = renameTo.trim();
    if (!g || !t) return;
    renameBusy = true;
    try {
      const r = await unwrap(api.PATCH('/api/graphs/{id}', { params: { path: { id: g.id } }, body: { base_revision: g.revision, title: t } }));
      items = items.map((x) => (x.id === g.id ? { ...x, title: r.title, revision: r.revision, updated_at: r.updated_at } : x));
      renaming = null;
      toasts.success('Renamed');
    } catch (err) {
      toasts.error(`Could not rename. ${reason(err)}`);
    } finally {
      renameBusy = false;
    }
  }

  // delete with client-side Undo: hide now, DELETE after 8 s (flushed with keepalive on pagehide)
  let confirmDel = $state<GraphSummary | null>(null);
  const pendingDeletes = new Map<number, ReturnType<typeof setTimeout>>();
  let hidden = $state<number[]>([]);
  function sendDelete(gid: number, keepalive = false) {
    pendingDeletes.delete(gid);
    if (keepalive) {
      void fetch(`${API_BASE}/api/graphs/${gid}`, { method: 'DELETE', credentials: 'include', keepalive: true }).catch(() => {});
      return;
    }
    void unwrap(api.DELETE('/api/graphs/{id}', { params: { path: { id: gid } } }))
      .then(() => {
        items = items.filter((x) => x.id !== gid);
      })
      .catch((e) => {
        hidden = hidden.filter((h) => h !== gid);
        toasts.error(`Could not delete the graph. ${reason(e)}`);
      });
  }
  function remove(g: GraphSummary) {
    confirmDel = null;
    hidden = [...hidden, g.id];
    pendingDeletes.set(
      g.id,
      setTimeout(() => sendDelete(g.id), 8000),
    );
    toasts.success('Graph deleted', {
      label: 'Undo',
      run: () => {
        clearTimeout(pendingDeletes.get(g.id));
        pendingDeletes.delete(g.id);
        hidden = hidden.filter((h) => h !== g.id);
      },
    });
  }

  const visible = $derived(items.filter((g) => !hidden.includes(g.id)));
  const menuFor = (g: GraphSummary) => [
    { label: 'Duplicate', run: () => void duplicate(g) },
    {
      label: 'Rename',
      run: () => {
        renaming = g;
        renameTo = g.title;
      },
    },
    { label: 'Delete', danger: true, run: () => (confirmDel = g) },
  ];

  // ------------------------------------------------------------------ keyboard
  let grid: HTMLElement | null = $state(null);
  function cardKey(e: KeyboardEvent, g: GraphSummary) {
    const cards = Array.from(grid?.querySelectorAll<HTMLElement>('[data-card]') ?? []);
    const i = cards.indexOf(e.currentTarget as HTMLElement);
    const cols = cards.filter((c) => c.getBoundingClientRect().top === cards[0]?.getBoundingClientRect().top).length || 1;
    let j = -1;
    if (e.key === 'ArrowRight') j = i + 1;
    else if (e.key === 'ArrowLeft') j = i - 1;
    else if (e.key === 'ArrowDown') j = i + cols;
    else if (e.key === 'ArrowUp') j = i - cols;
    else if (e.key === 'Delete') {
      e.preventDefault();
      confirmDel = g;
      return;
    } else if (e.key === 'd' || e.key === 'D') {
      e.preventDefault();
      void duplicate(g);
      return;
    } else return;
    e.preventDefault();
    cards[Math.max(0, Math.min(cards.length - 1, j))]?.focus();
  }
  let paletteOpen = $state(false);
  function onkeydown(e: KeyboardEvent) {
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      paletteOpen = !paletteOpen;
      return;
    }
    if (mod || e.altKey || isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if (e.key === '/') {
      e.preventDefault();
      searchEl?.focus();
    } else if (e.key === 'n' || e.key === 'N') {
      e.preventDefault();
      void create();
    }
  }
  const commands: Command[] = [
    { label: 'New graph', hint: 'N', run: () => void create() },
    { label: 'Search your graphs', hint: '/', run: () => searchEl?.focus() },
  ];

  onMount(() => {
    void load();
    void loadExamples();
    if (location.hash === '#examples') void tick().then(() => document.getElementById('examples')?.scrollIntoView());
    const flush = () => {
      for (const [gid, t] of pendingDeletes) {
        clearTimeout(t);
        sendDelete(gid, true);
      }
    };
    window.addEventListener('pagehide', flush);
    return () => {
      window.removeEventListener('pagehide', flush);
      // leaving the screen before the Undo window ends commits the delete
      for (const [gid, t] of pendingDeletes) {
        clearTimeout(t);
        sendDelete(gid);
      }
    };
  });
</script>

<svelte:window {onkeydown} />

<div class="flex min-h-screen flex-col">
  <TopBar>
    {#snippet actions()}
      <Button variant="ghost" onclick={() => (paletteOpen = true)}>Search commands <Kbd>Ctrl K</Kbd></Button>
    {/snippet}
  </TopBar>
  <main id="main" class="mx-auto w-full max-w-[1200px] flex-1 px-6 py-6">
    <div class="flex flex-wrap items-center justify-between gap-4">
      <h1 class="text-xl font-semibold">Your graphs</h1>
      <div class="flex items-center gap-3">
        <div role="search" class="relative">
          <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true" class="pointer-events-none absolute left-2.5 top-[9px] text-ink-3"><circle cx="7" cy="7" r="4.5" fill="none" stroke="currentColor" stroke-width="1.5" /><path d="m10.5 10.5 3 3" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" /></svg>
          <input
            bind:this={searchEl}
            bind:value={q}
            oninput={onsearch}
            onkeydown={(e) => {
              if (e.key === 'Escape' && q) {
                e.preventDefault();
                clearSearch();
              }
            }}
            type="search"
            class="u-input w-[320px] max-w-[60vw] pl-8"
            placeholder="Search graphs"
            aria-label="Search graphs"
          />
          <span class="pointer-events-none absolute right-2 top-[7px]"><Kbd>/</Kbd></span>
        </div>
        <Button variant="primary" onclick={() => create()} loading={creating}>New graph <Kbd>N</Kbd></Button>
      </div>
    </div>

    <section class="mt-6" aria-label="Graphs" aria-busy={loading ? 'true' : undefined}>
      {#if loading}
        <div class="grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-4" aria-hidden="true">
          {#each { length: 8 } as _, i (i)}
            <div class="overflow-hidden rounded-[10px] border border-line bg-surface">
              <div class="u-skel block aspect-[16/10] w-full rounded-none"></div>
              <div class="flex flex-col gap-2 p-3"><Skeleton width="70%" height={12} /><Skeleton width="40%" height={10} /></div>
            </div>
          {/each}
        </div>
      {:else if error}
        <ErrorState title="Could not load your graphs" message="The server did not answer. Check that Locus is running, then try again." onretry={() => load()} retryLabel="Try again" />
      {:else if visible.length === 0 && q.trim()}
        <EmptyState title={`No graph matches "${q.trim()}"`} message="Check the spelling or clear the search.">
          {#snippet action()}<Button onclick={clearSearch}>Clear search</Button>{/snippet}
        </EmptyState>
      {:else if visible.length === 0}
        <EmptyState title="Nothing plotted yet" message="Create a graph or start from an example below.">
          {#snippet action()}<Button variant="primary" onclick={() => create()}>New graph</Button>{/snippet}
        </EmptyState>
      {:else}
        <div bind:this={grid} role="list" class="grid grid-cols-[repeat(auto-fill,minmax(240px,1fr))] gap-4" data-testid="graph-grid">
          {#each visible as g (g.id)}
            <GraphCard
              href="/g/{g.id}"
              title={g.title}
              thumbnail={g.thumbnail_url}
              updatedAt={g.updated_at}
              shared={Boolean(g.share_slug)}
              sample={g.sample}
              menu={menuFor(g)}
              onkeydown={(e) => cardKey(e, g)}
            />
          {/each}
        </div>
        {#if nextCursor}
          <div class="mt-6 flex justify-center"><Button onclick={() => load(true)} loading={loadingMore}>Show more</Button></div>
        {/if}
      {/if}
    </section>

    <section id="examples" class="mt-10" aria-labelledby="examples-h">
      <h2 id="examples-h" class="text-[15px] font-semibold">Start from an example</h2>
      {#if examplesError}
        <p class="mt-2 text-sm text-ink-2">Examples are not available right now.</p>
      {:else}
        <div role="list" class="mt-3 grid grid-cols-[repeat(auto-fill,minmax(200px,1fr))] gap-4" data-testid="examples">
          {#each examples as ex (ex.key)}
            <GraphCard
              href="#examples"
              title={ex.title}
              thumbnail={ex.thumbnail_url}
              sample={ex.sample}
              onclick={(e) => {
                e.preventDefault();
                void create({ title: ex.title, state: ex.state, sample: ex.sample });
              }}
            />
          {/each}
        </div>
      {/if}
    </section>
  </main>
</div>

<ConfirmDialog
  open={confirmDel != null}
  title={`Delete "${confirmDel?.title ?? ''}"?`}
  message="This removes the graph and its history. This cannot be undone."
  confirmLabel="Delete graph"
  danger
  onconfirm={() => confirmDel && remove(confirmDel)}
  oncancel={() => (confirmDel = null)}
/>

<Modal open={renaming != null} title="Rename graph" onclose={() => (renaming = null)}>
  <form id="rename-form" onsubmit={rename}><Input label="Title" bind:value={renameTo} maxlength={120} /></form>
  {#snippet footer()}
    <Button variant="ghost" onclick={() => (renaming = null)}>Cancel</Button>
    <Button variant="primary" type="submit" form="rename-form" loading={renameBusy}>Rename</Button>
  {/snippet}
</Modal>

<CommandPalette bind:open={paletteOpen} actions={commands} />
