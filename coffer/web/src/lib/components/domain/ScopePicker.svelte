<script lang="ts">
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import { onMount } from 'svelte';
  import { api, unwrap } from '../../api/client';
  import Icon from '../ui/Icon.svelte';

  /** Multi-select folder tree (checkboxes) for agent scope. */
  let { selected, label }: { selected: SvelteSet<string>; label: string } = $props();

  interface Node {
    id: string;
    name: string;
    path: string;
    hasChildren: boolean;
    children: string[] | null;
    open: boolean;
    loading: boolean;
  }
  const nodes = new SvelteMap<string, Node>();
  let roots = $state<string[]>([]);
  let failed = $state(false);

  async function load(id: string) {
    const n = nodes.get(id);
    if (!n || n.children || n.loading) return;
    nodes.set(id, { ...n, loading: true });
    try {
      const page = await unwrap(api.GET('/items/{item_id}/children', { params: { path: { item_id: id }, query: { kind: 'folder', limit: 200 } } }));
      const kids = page.items.filter((i) => i.kind === 'folder');
      for (const k of kids) if (!nodes.has(k.id)) nodes.set(k.id, { id: k.id, name: k.name, path: k.path, hasChildren: k.has_children ?? true, children: null, open: false, loading: false });
      nodes.set(id, { ...nodes.get(id)!, children: kids.map((k) => k.id), loading: false, hasChildren: kids.length > 0 });
    } catch {
      nodes.set(id, { ...nodes.get(id)!, loading: false });
      failed = true;
    }
  }

  onMount(async () => {
    try {
      const s = await unwrap(api.GET('/sources'));
      for (const src of s.sources) nodes.set(src.root_item_id, { id: src.root_item_id, name: src.name, path: '/', hasChildren: true, children: null, open: true, loading: false });
      roots = s.sources.map((x) => x.root_item_id);
      await Promise.all(roots.map(load));
    } catch {
      failed = true;
    }
  });

  function toggleOpen(id: string) {
    const n = nodes.get(id);
    if (!n) return;
    nodes.set(id, { ...n, open: !n.open });
    if (!n.open) void load(id);
  }
  function toggle(id: string) {
    if (selected.has(id)) selected.delete(id);
    else selected.add(id);
  }
</script>

{#snippet row(id: string, depth: number)}
  {@const n = nodes.get(id)}
  {#if n}
    <li>
      <div class="flex h-7 items-center gap-1" style="padding-left:{depth * 16}px">
        <button
          type="button"
          class="flex size-6 items-center justify-center rounded-xs text-muted hover:bg-sunken {n.hasChildren ? '' : 'invisible'}"
          aria-label="{n.open ? 'Collapse' : 'Expand'} {n.name}"
          aria-expanded={n.open}
          onclick={() => toggleOpen(id)}><Icon name={n.open ? 'chevron-down' : 'chevron-right'} size={14} /></button
        >
        <label class="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-sm">
          <input type="checkbox" class="accent-(--c-accent)" checked={selected.has(id)} onchange={() => toggle(id)} />
          <Icon name="folder" size={14} class="text-muted" />
          <span class="truncate">{n.name}</span>
        </label>
      </div>
      {#if n.open && n.children?.length}
        <ul>{#each n.children as c (c)}{@render row(c, depth + 1)}{/each}</ul>
      {/if}
    </li>
  {/if}
{/snippet}

<fieldset class="flex flex-col gap-1">
  <legend class="mb-1 text-xs font-semibold text-muted">{label}</legend>
  <div class="max-h-56 overflow-y-auto rounded-md border border-line-strong bg-raised p-1">
    {#if failed}<p class="p-2 text-sm text-danger">Couldn't load folders.</p>{/if}
    {#if roots.length === 0 && !failed}<span class="skeleton m-2 block h-3 w-40 rounded-sm" aria-hidden="true"></span>{/if}
    <ul>{#each roots as r (r)}{@render row(r, 0)}{/each}</ul>
  </div>
  <p class="text-xs text-muted">{selected.size} {selected.size === 1 ? 'folder' : 'folders'} selected. The agent reaches only what its owner reaches inside these folders.</p>
</fieldset>
