<script lang="ts">
  import { api, unwrap, API_BASE } from '../../api/client';
  import type { ItemDetail } from '../../api/types';
  import { Resource } from '../../resource.svelte';
  import { session } from '../../session.svelte';
  import { toasts } from '../../toast.svelte';
  import Drawer from '../../components/ui/Drawer.svelte';
  import Tabs from '../../components/ui/Tabs.svelte';
  import Button from '../../components/ui/Button.svelte';
  import LabelPill from '../../components/ui/LabelPill.svelte';
  import ErrorState from '../../components/ui/ErrorState.svelte';
  import PreviewTab from './PreviewTab.svelte';
  import AccessTab from './AccessTab.svelte';
  import LabelTab from './LabelTab.svelte';
  import LinksTab from './LinksTab.svelte';
  import { bytes, shortDate } from '../../format';

  let {
    itemId,
    tab = $bindable('preview'),
    onclose,
    onchanged,
    onshare,
    onopenfolder,
  }: {
    itemId: string;
    tab?: string;
    onclose: () => void;
    onchanged: () => void;
    onshare: (item: ItemDetail) => void;
    onopenfolder: (id: string) => void;
  } = $props();

  const res = new Resource<ItemDetail>();
  const load = (quiet = false) => res.load((signal) => unwrap(api.GET('/items/{item_id}', { params: { path: { item_id: itemId } }, signal })), { quiet });
  $effect(() => {
    void itemId;
    void load();
  });

  function changed() {
    void load(true);
    onchanged();
  }

  async function download() {
    const it = res.data;
    if (!it) return;
    try {
      const headers: Record<string, string> = {};
      if (session.viewAsId) headers['X-View-As'] = session.viewAsId;
      const r = await fetch(`${API_BASE}/items/${it.id}/content`, { credentials: 'include', headers });
      if (!r.ok) {
        const p = (await r.json().catch(() => null)) as { detail?: string } | null;
        toasts.error(p?.detail ?? `Download failed (${r.status}).`);
        return;
      }
      const url = URL.createObjectURL(await r.blob());
      const a = document.createElement('a');
      a.href = url;
      a.download = it.name;
      a.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch {
      toasts.error("Download failed. Can't reach the Coffer server.");
    }
  }

  const item = $derived(res.data);
  const tabs = $derived([
    { id: 'preview', label: item?.kind === 'folder' ? 'Details' : 'Preview' },
    { id: 'access', label: 'Access', count: item?.access_count ?? null },
    { id: 'label', label: 'Label' },
    { id: 'links', label: 'Links', count: item?.links.length ?? null },
  ]);
  const shareReason = $derived(session.writeBlock ?? (item && !item.can.includes('share') ? (item.read_only_reason ?? 'You need Manager on this item to share it') : null));
</script>

<Drawer title={item?.name ?? 'Loading'} subtitle={item?.path ?? ''} {onclose}>
  {#snippet header()}
    {#if item}
      <div class="mt-2 flex flex-wrap items-center gap-2 text-xs text-muted">
        {#if item.label.effective}<LabelPill label={item.label.effective} inherited={!item.label.own} from={item.label.inherited_from?.path ?? null} />{/if}
        {#if item.kind === 'file'}<span class="font-mono">{bytes(item.size_bytes)}</span>{/if}
        <span>Modified {shortDate(item.modified_at)}</span>
        {#if item.my_role}<span>· You: {item.my_role}</span>{/if}
      </div>
    {/if}
  {/snippet}
  {#if res.status === 'error'}
    <ErrorState title="Couldn't load this item" error={res.error} onretry={() => load()} />
  {:else if !item}
    <div class="flex flex-col gap-3 p-4" aria-hidden="true">
      <span class="skeleton h-8 w-full rounded-sm"></span>
      {#each [80, 60, 90, 50] as w, i (i)}<span class="skeleton h-3 rounded-sm" style="width:{w}%"></span>{/each}
    </div>
  {:else}
    <Tabs {tabs} bind:active={tab} label="Item details">
      {#snippet panel(id)}
        {#if id === 'preview'}<PreviewTab {item} ondownload={download} onopenfolder={() => onopenfolder(item.id)} />
        {:else if id === 'access'}<AccessTab {item} onchanged={changed} />
        {:else if id === 'label'}<LabelTab {item} onchanged={changed} />
        {:else}<LinksTab {item} onchanged={changed} />
        {/if}
      {/snippet}
    </Tabs>
  {/if}
  {#snippet footer()}
    {#if item?.kind === 'file'}
      <Button icon="download" disabledReason={item.can.includes('download') ? null : 'You need Viewer to download'} onclick={download}>Download</Button>
    {:else if item}
      <Button icon="folder" onclick={() => onopenfolder(item.id)}>Open folder</Button>
    {/if}
    <Button variant="primary" icon="share" disabledReason={shareReason} disabled={!item} onclick={() => item && onshare(item)} kbd="s">Share</Button>
  {/snippet}
</Drawer>
