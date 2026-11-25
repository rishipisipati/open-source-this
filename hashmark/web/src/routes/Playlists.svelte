<script lang="ts">
  // Playlists list: name, clips, total duration, last edited, Present; delete via row menu.
  import { api, unwrap, reason } from '../lib/api/client';
  import type { PlaylistSummary } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { router } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { int, relative } from '../lib/format';
  import { mmss } from '../lib/time';
  import Table from '../lib/components/Table.svelte';
  import type { Column, Sort } from '../lib/components/table';
  import Button from '../lib/components/Button.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import RowMenu from '../lib/hm/RowMenu.svelte';

  const list = new Resource<PlaylistSummary[]>(() => unwrap(api.GET('/api/playlists')));
  void list.load();
  let sort = $state<Sort>(null);
  const columns: Column<PlaylistSummary>[] = [
    { key: 'name', label: 'Name', sortable: true },
    { key: 'clip_count', label: 'Clips', sortable: true, align: 'right' },
    { key: 'total_duration_ms', label: 'Total duration', sortable: true, align: 'right' },
    { key: 'updated_at', label: 'Last edited', sortable: true },
    { key: 'actions', label: 'Actions', align: 'right' },
  ];
  let toDelete = $state<PlaylistSummary | null>(null);
  let busy = $state(false);
  async function doDelete() {
    if (!toDelete) return;
    busy = true;
    try {
      await unwrap(api.DELETE('/api/playlists/{playlistId}', { params: { path: { playlistId: toDelete.id } } }));
      toasts.success('Playlist deleted.');
      toDelete = null;
      void list.load();
    } catch (e) {
      toasts.error(`Couldn't delete that playlist. ${reason(e)}`);
    } finally {
      busy = false;
    }
  }
</script>

<div class="mx-auto flex w-full max-w-[1100px] flex-col gap-4 px-6 py-6">
  <h1 class="text-xl font-[650]">Playlists</h1>
  {#if list.error}
    <div class="u-card p-6" data-state="error"><ErrorState message="Couldn't load playlists." onretry={() => list.load()} /></div>
  {:else if list.data && list.data.length === 0}
    <div class="u-card p-8">
      <EmptyState title="No playlists yet" message="Build one from the Analyze screen: filter instances, then Save as playlist.">
        {#snippet action()}<Button variant="primary" onclick={() => router.go('/')}>Go to Analyze</Button>{/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="u-card overflow-visible">
      <Table caption="Playlists" {columns} rows={list.data ?? []} key={(r) => r.id} bind:sort loading={!list.data} onrowclick={(p) => router.go(`/playlists/${p.id}`)}>
        {#snippet row(p)}
          <td class="font-medium">{p.name}</td>
          <td class="r num">{int(p.clip_count)}</td>
          <td class="r num">{mmss(p.total_duration_ms)}</td>
          <td>{relative(p.updated_at)}</td>
          <td class="r">
            <span class="inline-flex items-center gap-1">
              <Button size="sm" onclick={(e) => { e.stopPropagation(); router.go(`/playlists/${p.id}?present=1`); }}>Present</Button>
              <RowMenu label="More actions for {p.name}" items={[{ label: 'Edit', run: () => router.go(`/playlists/${p.id}`) }, { label: 'Delete', danger: true, run: () => (toDelete = p) }]} />
            </span>
          </td>
        {/snippet}
      </Table>
    </div>
  {/if}
</div>

<ConfirmDialog
  open={toDelete != null}
  title="Delete playlist"
  message="Delete this playlist? Clips are removed; instances stay."
  confirmLabel="Delete"
  danger
  {busy}
  onconfirm={doDelete}
  oncancel={() => (toDelete = null)}
/>
