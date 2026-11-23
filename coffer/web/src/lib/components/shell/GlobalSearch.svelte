<script lang="ts">
  import Combobox from '../ui/Combobox.svelte';
  import Icon from '../ui/Icon.svelte';
  import Kbd from '../ui/Kbd.svelte';
  import LabelPill from '../ui/LabelPill.svelte';
  import { api, unwrap, isAbort } from '../../api/client';
  import type { SearchHit } from '../../api/types';
  import { Debounced } from '../../debounce';
  import { router } from '../../router.svelte';

  let { input = $bindable(null) }: { input?: HTMLInputElement | null } = $props();
  let hits = $state<SearchHit[]>([]);
  let loading = $state(false);
  let failed = $state(false);
  let query = $state('');

  const search = new Debounced(async (signal: AbortSignal, q: string) => {
    if (!q.trim()) {
      hits = [];
      loading = false;
      return;
    }
    loading = true;
    try {
      const r = await unwrap(api.GET('/search', { params: { query: { q: q.trim() } }, signal }));
      hits = [...r.folders, ...r.files];
      failed = false;
    } catch (e) {
      if (isAbort(e)) return;
      hits = [];
      failed = true;
    } finally {
      if (!signal.aborted) loading = false;
    }
  });

  function open(h: SearchHit) {
    if (h.kind === 'folder') router.go(`/files/${h.id}`);
    else router.go('/files', { open: h.id });
    input?.blur();
  }
</script>

<Combobox
  label="Search files and text"
  hideLabel
  placeholder="Search files and text"
  class="w-full max-w-105"
  items={hits}
  getKey={(h) => h.id}
  getText={(h) => h.name}
  groupOf={(h) => (h.kind === 'folder' ? 'Folders' : 'Files')}
  groupOrder={['Files', 'Folders']}
  bind:query
  bind:input
  {loading}
  clearOnPick
  emptyText={failed ? "Search failed. Try again." : query.trim() ? 'No files or folders match' : 'Type to search names and text'}
  onquery={(q) => search.run(q)}
  onpick={open}
>
  {#snippet icon()}<Icon name="search" size={16} />{/snippet}
  {#snippet kbdHint()}<Kbd keys="/" />{/snippet}
  {#snippet option(h)}
    <Icon name={h.kind === 'folder' ? 'folder' : 'file'} size={16} class="text-muted" />
    <span class="flex min-w-0 flex-1 flex-col">
      <span class="flex items-center gap-2">
        <span class="truncate font-semibold">{h.name}</span>
        {#if h.label}<LabelPill label={h.label} />{/if}
      </span>
      <span class="truncate font-mono text-2xs text-muted">{h.path}</span>
      {#if h.snippet_parts.length}
        <span class="line-clamp-1 text-xs text-muted">
          {#each h.snippet_parts as p, i (i)}{#if p.match}<mark class="rounded-xs bg-accent-soft px-0.5 font-semibold text-accent-ink">{p.text}</mark>{:else}{p.text}{/if}{/each}
        </span>
      {/if}
    </span>
  {/snippet}
</Combobox>
