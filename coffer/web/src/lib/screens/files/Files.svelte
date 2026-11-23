<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, unwrap, ApiError, isAbort, errorMessage } from '../../api/client';
  import type { ItemDetail, ItemSummary, Source } from '../../api/types';
  import { Resource } from '../../resource.svelte';
  import { router } from '../../router.svelte';
  import { session } from '../../session.svelte';
  import { toasts } from '../../toast.svelte';
  import { onKeys } from '../../keys';
  import { bytes, shortDate, num, plural } from '../../format';
  import DataTable from '../../components/ui/DataTable.svelte';
  import Button from '../../components/ui/Button.svelte';
  import Icon from '../../components/ui/Icon.svelte';
  import LabelPill from '../../components/ui/LabelPill.svelte';
  import Skeleton from '../../components/ui/Skeleton.svelte';
  import EmptyState from '../../components/ui/EmptyState.svelte';
  import ErrorState from '../../components/ui/ErrorState.svelte';
  import Modal from '../../components/ui/Modal.svelte';
  import FolderTree from './FolderTree.svelte';
  import ItemDrawer from './ItemDrawer.svelte';
  import ShareModal from './ShareModal.svelte';
  import NameModal from './NameModal.svelte';

  type SortKey = 'name' | 'size' | 'modified' | 'label';
  const SORT_CYCLE: { key: SortKey; dir: 'asc' | 'desc' }[] = [
    { key: 'name', dir: 'asc' },
    { key: 'name', dir: 'desc' },
    { key: 'modified', dir: 'desc' },
    { key: 'size', dir: 'desc' },
    { key: 'label', dir: 'desc' },
  ];

  const sources = new Resource<Source[]>();
  const folder = new Resource<ItemDetail>();
  const loadSources = () => sources.load(async (signal) => (await unwrap(api.GET('/sources', { signal }))).sources);

  const folderId = $derived(router.param ?? sources.data?.[0]?.root_item_id ?? null);
  const roots = $derived((sources.data ?? []).map((s) => ({ id: s.root_item_id, name: s.name })));

  let rows = $state<ItemSummary[]>([]);
  let next = $state<string | null>(null);
  let status = $state<'loading' | 'ready' | 'error'>('loading');
  let listError = $state<ApiError | null>(null);
  let loadingMore = $state(false);
  let sort = $state<{ key: SortKey; dir: 'asc' | 'desc' }>({ key: 'name', dir: 'asc' });
  let filter = $state('');
  let activeKey = $state<string | null>(null);
  let selected = $state(new Set<string>());
  let drawerId = $state<string | null>(null);
  let drawerTab = $state('preview');
  let modal = $state<null | 'new' | 'rename' | 'trash' | 'share'>(null);
  let shareTarget = $state<{ id: string; name: string; path: string } | null>(null);
  let renameTarget = $state<ItemSummary | null>(null);
  let trashTargets = $state<ItemSummary[]>([]);
  let trashBusy = $state(false);
  let trashError = $state<string | null>(null);
  let fileInput: HTMLInputElement | null = $state(null);
  let uploading = $state(false);
  let grid: HTMLTableElement | null = $state(null);
  let ctrl: AbortController | null = null;
  let filterTimer: ReturnType<typeof setTimeout> | null = null;

  async function loadRows(append = false) {
    const id = folderId;
    if (!id) return;
    ctrl?.abort();
    const c = new AbortController();
    ctrl = c;
    if (append) loadingMore = true;
    else status = 'loading';
    try {
      const page = await unwrap(
        api.GET('/items/{item_id}/children', {
          params: {
            path: { item_id: id },
            query: {
              kind: 'all',
              sort: sort.dir === 'desc' ? (`-${sort.key}` as const) : sort.key,
              limit: 100,
              ...(filter.trim() ? { q: filter.trim() } : {}),
              ...(append && next ? { cursor: next } : {}),
            },
          },
          signal: c.signal,
        }),
      );
      rows = append ? [...rows, ...page.items] : page.items;
      next = page.next_cursor;
      status = 'ready';
      listError = null;
    } catch (e) {
      if (isAbort(e)) return;
      if (append) toasts.error(`Couldn't load more items. ${errorMessage(e)}`);
      else {
        listError = e instanceof ApiError ? e : null;
        status = 'error';
      }
    } finally {
      if (ctrl === c) loadingMore = false;
    }
  }
  const loadFolder = (quiet = false) => {
    const id = folderId;
    if (id) void folder.load((signal) => unwrap(api.GET('/items/{item_id}', { params: { path: { item_id: id } }, signal })), { quiet });
  };
  function reload() {
    void loadRows();
    loadFolder(true);
  }

  onMount(() => {
    void loadSources();
  });

  // Folder change: reset selection and load.
  let lastFolder: string | null = null;
  $effect(() => {
    const id = folderId;
    if (!id || id === lastFolder) return;
    lastFolder = id;
    selected = new Set();
    activeKey = null;
    filter = '';
    void loadRows();
    loadFolder();
  });

  // Deep link from search: #/files?open=<itemId> -> resolve parent, open drawer.
  $effect(() => {
    const open = router.get('open');
    if (!open) return;
    void (async () => {
      try {
        const it = await unwrap(api.GET('/items/{item_id}', { params: { path: { item_id: open } } }));
        const parent = it.kind === 'file' ? it.parent_id : it.id;
        router.setQuery({ open: null });
        if (parent && parent !== folderId) router.go(`/files/${parent}`, {}, { replace: true });
        drawerTab = 'preview';
        drawerId = it.id;
        activeKey = it.id;
      } catch (e) {
        router.setQuery({ open: null });
        toasts.error(`Couldn't open that item. ${errorMessage(e)}`);
      }
    })();
  });

  const can = $derived(folder.data?.can ?? []);
  // Rename/trash act on children: they need Editor on this folder (its `upload` capability),
  // not the folder's own rename/trash capability (which the root never has).
  const writeReason = (perm: 'upload' | 'rename' | 'trash' | 'share'): string | null =>
    session.writeBlock ?? (folder.data && !can.includes(perm === 'share' ? 'share' : 'upload') ? (folder.data.read_only_reason ?? `You need ${perm === 'share' ? 'Manager' : 'Editor'} on this folder`) : null);
  const activeRow = $derived(rows.find((r) => r.id === activeKey) ?? null);
  const crumbs = $derived.by(() => {
    const f = folder.data;
    if (!f) return [] as { id: string; name: string }[];
    const rootName = sources.data?.find((s) => s.root_item_id === (f.breadcrumb[0]?.id ?? f.id))?.name;
    const list = [...f.breadcrumb, { id: f.id, name: f.name }];
    return list.map((c, i) => ({ id: c.id, name: i === 0 && rootName && f.parent_id === null && list.length === 1 ? rootName : c.name }));
  });
  const ancestors = $derived(folder.data ? [...folder.data.breadcrumb.map((b) => b.id), folder.data.id] : []);

  function setSort(key: string) {
    const k = key as SortKey;
    sort = sort.key === k ? { key: k, dir: sort.dir === 'asc' ? 'desc' : 'asc' } : { key: k, dir: k === 'name' ? 'asc' : 'desc' };
    void loadRows();
  }
  function cycleSort() {
    const i = SORT_CYCLE.findIndex((s) => s.key === sort.key && s.dir === sort.dir);
    sort = SORT_CYCLE[(i + 1) % SORT_CYCLE.length]!;
    toasts.show(`Sorted by ${sort.key}, ${sort.dir === 'asc' ? 'ascending' : 'descending'}`);
    void loadRows();
  }

  function openDrawer(r: ItemSummary, tab = 'preview') {
    drawerTab = tab;
    drawerId = r.id;
  }
  function goFolder(id: string) {
    drawerId = null;
    router.go(`/files/${id}`);
  }

  function share(target: { id: string; name: string; path: string }) {
    if (session.writeBlock) return toasts.error(session.writeBlock);
    shareTarget = { id: target.id, name: target.name, path: target.path };
    modal = 'share';
  }
  function startRename(r: ItemSummary | null) {
    if (!r) return;
    const why = writeReason('rename');
    if (why) return toasts.error(why);
    renameTarget = r;
    modal = 'rename';
  }
  function startTrash() {
    const list = selected.size ? rows.filter((r) => selected.has(r.id)) : activeRow ? [activeRow] : [];
    if (!list.length) return;
    const why = writeReason('trash');
    if (why) return toasts.error(why);
    trashTargets = list;
    trashError = null;
    modal = 'trash';
  }
  function startUpload() {
    const why = writeReason('upload');
    if (why) return toasts.error(why);
    fileInput?.click();
  }
  function startNew() {
    const why = writeReason('upload');
    if (why) return toasts.error(why);
    modal = 'new';
  }

  async function createFolder(name: string): Promise<string | null> {
    if (!folderId) return 'No folder selected.';
    try {
      const it = await unwrap(api.POST('/items/{item_id}/folders', { params: { path: { item_id: folderId } }, body: { name } }));
      toasts.show(`Created folder ${it.name}`);
      modal = null;
      await loadRows();
      activeKey = it.id;
      return null;
    } catch (e) {
      return e instanceof ApiError && e.code === 'name_taken' ? `A file or folder named ${name} already exists here.` : errorMessage(e);
    }
  }
  async function rename(name: string): Promise<string | null> {
    const t = renameTarget;
    if (!t) return null;
    try {
      const it = await unwrap(api.PATCH('/items/{item_id}', { params: { path: { item_id: t.id } }, body: { name } }));
      toasts.show(`Renamed to ${it.name}`);
      modal = null;
      void loadRows();
      return null;
    } catch (e) {
      return e instanceof ApiError && e.code === 'name_taken' ? `A file or folder named ${name} already exists here.` : errorMessage(e);
    }
  }
  async function trash() {
    trashBusy = true;
    trashError = null;
    try {
      await unwrap(api.POST('/items/trash', { body: { item_ids: trashTargets.map((t) => t.id) } }));
      toasts.show(trashTargets.length === 1 ? `Moved ${trashTargets[0]!.name} to trash` : `Moved ${trashTargets.length} items to trash`);
      if (drawerId && trashTargets.some((t) => t.id === drawerId)) drawerId = null;
      selected = new Set();
      modal = null;
      reload();
    } catch (e) {
      trashError = errorMessage(e);
    } finally {
      trashBusy = false;
    }
  }
  async function upload(files: FileList | null) {
    if (!files?.length || !folderId) return;
    const fd = new FormData();
    for (const f of Array.from(files)) fd.append('files[]', f, f.name);
    uploading = true;
    try {
      const r = await unwrap(
        api.POST('/items/{item_id}/files', {
          params: { path: { item_id: folderId }, query: { on_conflict: 'rename' } },
          body: { files: [] },
          bodySerializer: () => fd,
        }),
      );
      toasts.show(`Uploaded ${plural(r.items.length, 'file')}`);
      reload();
    } catch (e) {
      toasts.error(`Upload failed. ${errorMessage(e)}`);
    } finally {
      uploading = false;
      if (fileInput) fileInput.value = '';
    }
  }

  function parentFolder() {
    const p = folder.data?.parent_id;
    if (p) goFolder(p);
  }

  onMount(() =>
    onKeys((e) => {
      if (e.metaKey || e.ctrlKey || e.altKey || modal) return false;
      const k = e.key;
      if (k === 'n') return (startNew(), true);
      if (k === 'u') return (startUpload(), true);
      if (k === 'S' && e.shiftKey) return (cycleSort(), true);
      if (k === 'Backspace' && !drawerId) return (parentFolder(), true);
      if (k === 's') {
        const t = activeRow ?? folder.data;
        if (t) share(t);
        return true;
      }
      if ((k === 'r' || k === 'F2') && activeRow) return (startRename(activeRow), true);
      if (k === 'Delete' && (activeRow || selected.size)) return (startTrash(), true);
      if (k === 'l' && activeRow) return (openDrawer(activeRow, 'label'), true);
      return false;
    }),
  );

  async function focusGrid() {
    await tick();
    grid?.querySelector<HTMLElement>('tbody tr[tabindex="0"]')?.focus();
  }
</script>

<div class="flex h-full">
  <aside class="flex w-65 shrink-0 flex-col overflow-y-auto border-r border-line bg-surface" aria-label="Folder tree">
    {#if sources.status === 'loading' || sources.status === 'idle'}
      <div class="flex flex-col gap-2 p-3" aria-hidden="true">
        {#each [70, 50, 60, 45, 55] as w, i (i)}<span class="skeleton h-4 rounded-sm" style="width:{w}%"></span>{/each}
      </div>
    {:else if sources.data?.length}
      <FolderTree {roots} currentId={folderId} {ancestors} onnavigate={goFolder} />
    {/if}
  </aside>

  <section class="flex min-w-0 flex-1 flex-col bg-surface {drawerId ? 'pr-(--size-drawer)' : ''}">
    {#if sources.status === 'error'}
      <ErrorState title="Couldn't load this folder" error={sources.error} onretry={loadSources} />
    {:else if sources.status === 'ready' && !sources.data?.length}
      <EmptyState icon="folder" title="No storage connected" body="No storage connected. Set COFFER_SOURCES and restart, or ask an admin.">
        {#snippet action()}<Button variant="primary" onclick={() => router.go('/policy')}>Open Policy</Button>{/snippet}
      </EmptyState>
    {:else}
      <div class="flex h-12 shrink-0 items-center gap-2 border-b border-line px-3">
        <nav aria-label="Breadcrumb" class="min-w-0 flex-1">
          <ol class="flex items-center gap-1 text-sm">
            {#each crumbs as c, i (c.id)}
              {#if i > 0}<li aria-hidden="true" class="text-faint">/</li>{/if}
              <li class="min-w-0">
                {#if i === crumbs.length - 1}
                  <span aria-current="page" class="truncate font-semibold text-ink">{c.name}</span>
                {:else}
                  <a href={router.href(`/files/${c.id}`)} class="truncate text-muted hover:text-ink hover:underline">{c.name}</a>
                {/if}
              </li>
            {/each}
            {#if folder.status === 'loading' && !crumbs.length}<li><span class="skeleton block h-3 w-32 rounded-sm"></span></li>{/if}
          </ol>
        </nav>
        <div class="relative w-52">
          <span class="pointer-events-none absolute top-2 left-2.5 text-muted"><Icon name="filter" size={16} /></span>
          <label for="folder-filter" class="sr-only">Filter this folder</label>
          <input
            id="folder-filter"
            type="search"
            placeholder="Filter this folder"
            bind:value={filter}
            oninput={() => {
              if (filterTimer) clearTimeout(filterTimer);
              filterTimer = setTimeout(() => void loadRows(), 150);
            }}
            onkeydown={(e) => {
              if (e.key === 'ArrowDown') {
                e.preventDefault();
                void focusGrid();
              }
            }}
            class="h-control w-full rounded-md border border-line-strong bg-raised pr-2 pl-8 text-sm placeholder:text-faint"
          />
        </div>
        <Button icon="upload" loading={uploading} disabledReason={writeReason('upload')} onclick={startUpload} kbd="u">Upload</Button>
        <Button icon="folder-plus" disabledReason={writeReason('upload')} onclick={startNew} kbd="n">New folder</Button>
        <Button variant="primary" icon="share" disabledReason={writeReason('share')} onclick={() => { const t = activeRow ?? folder.data; if (t) share(t); }} kbd="s">Share</Button>
        <input bind:this={fileInput} type="file" multiple class="hidden" aria-hidden="true" tabindex="-1" onchange={(e) => upload(e.currentTarget.files)} />
      </div>

      <div class="min-h-0 flex-1 overflow-auto">
        {#if status === 'loading'}
          <div class="h-7 border-b border-line bg-sunken"></div>
          <Skeleton rows={8} />
        {:else if status === 'error'}
          <ErrorState title="Couldn't load this folder" error={listError} onretry={() => loadRows()} />
        {:else if rows.length === 0}
          {#if filter.trim()}
            <EmptyState icon="filter" title="Nothing matches" body="No files or folders here match “{filter.trim()}”.">
              {#snippet action()}<Button onclick={() => { filter = ''; void loadRows(); }}>Clear filter</Button>{/snippet}
            </EmptyState>
          {:else}
            <EmptyState icon="folder" title="This folder is empty" body="Upload files or create a folder. Files stay in your own storage.">
              {#snippet action()}<Button variant="primary" icon="upload" disabledReason={writeReason('upload')} onclick={startUpload}>Upload</Button>{/snippet}
            </EmptyState>
          {/if}
        {:else}
          <DataTable
            bind:grid
            {rows}
            label="Files in {folder.data?.name ?? 'folder'}"
            getKey={(r) => r.id}
            checkboxes
            bind:activeKey
            bind:selected
            sort={sort}
            onsort={setSort}
            onopen={(r) => openDrawer(r)}
            columns={[
              { key: 'name', label: 'Name', sortable: true },
              { key: 'label', label: 'Label', sortable: true, width: '9rem' },
              { key: 'size', label: 'Size', sortable: true, align: 'right', width: '6rem' },
              { key: 'modified', label: 'Modified', sortable: true, width: '8rem' },
              { key: 'access', label: 'Access', align: 'right', width: '5rem' },
            ]}
          >
            {#snippet cell(r, key)}
              {#if key === 'name'}
                <span class="flex items-center gap-2">
                  <Icon name={r.kind === 'folder' ? 'folder' : 'file'} size={16} class={r.kind === 'folder' ? 'text-accent' : 'text-muted'} />
                  {#if r.kind === 'folder'}
                    <a
                      href={router.href(`/files/${r.id}`)}
                      tabindex="-1"
                      class="truncate font-semibold text-ink hover:underline"
                      onclick={(e) => { e.stopPropagation(); drawerId = null; }}
                    >{r.name}</a>
                  {:else}
                    <span class="truncate text-ink">{r.name}</span>
                  {/if}
                </span>
              {:else if key === 'label'}
                {#if r.label.effective}<LabelPill label={r.label.effective} inherited={!r.label.own} from={r.label.inherited_from?.path ?? null} />{/if}
              {:else if key === 'size'}
                <span class="text-muted">{r.kind === 'file' ? bytes(r.size_bytes) : r.file_count !== undefined ? plural(r.file_count, 'file') : ''}</span>
              {:else if key === 'modified'}
                <span class="text-muted">{shortDate(r.modified_at)}</span>
              {:else}
                <span title="{r.access_count} principals reach this">{num(r.access_count)}</span>
              {/if}
            {/snippet}
            {#snippet footer()}
              <div class="flex h-12 items-center gap-3 px-3 text-xs text-muted">
                <span>{plural(rows.length, 'item')}{selected.size ? ` · ${selected.size} selected` : ''}</span>
                {#if selected.size}<Button size="sm" variant="ghost" icon="trash" disabledReason={writeReason('trash')} onclick={startTrash}>Move to trash</Button>{/if}
                {#if next}<Button size="sm" loading={loadingMore} onclick={() => loadRows(true)}>Load more</Button>{/if}
              </div>
            {/snippet}
          </DataTable>
        {/if}
      </div>
    {/if}
  </section>
</div>

{#if drawerId}
  <ItemDrawer
    itemId={drawerId}
    bind:tab={drawerTab}
    onclose={() => (drawerId = null)}
    onchanged={() => void loadRows()}
    onshare={(it) => share(it)}
    onopenfolder={(id) => goFolder(id)}
  />
{/if}

{#if modal === 'share' && shareTarget}
  <ShareModal item={shareTarget} onclose={() => (modal = null)} ondone={reload} />
{:else if modal === 'new'}
  <NameModal title="New folder" action="Create folder" onclose={() => (modal = null)} onsave={createFolder} />
{:else if modal === 'rename' && renameTarget}
  <NameModal title="Rename {renameTarget.name}" initial={renameTarget.name} action="Rename" onclose={() => (modal = null)} onsave={rename} />
{:else if modal === 'trash'}
  <Modal title={trashTargets.length === 1 ? `Move ${trashTargets[0]?.name} to trash?` : `Move ${trashTargets.length} items to trash?`} onclose={() => (modal = null)}>
    <p class="text-sm text-muted">Coffer hides {trashTargets.length === 1 ? 'it' : 'them'} and {trashTargets.some((t) => t.kind === 'folder') ? 'everything inside' : 'any share links'}. The bytes stay in your bucket.</p>
    {#if trashError}<p role="alert" class="mt-3 rounded-md bg-danger-soft px-3 py-2 text-sm text-danger">{trashError}</p>{/if}
    {#snippet footer()}
      <Button data-cancel onclick={() => (modal = null)}>Cancel</Button>
      <Button variant="danger" icon="trash" loading={trashBusy} onclick={trash}>Move to trash</Button>
    {/snippet}
  </Modal>
{/if}
