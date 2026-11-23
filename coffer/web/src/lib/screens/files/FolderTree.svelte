<script lang="ts">
  import { SvelteMap } from 'svelte/reactivity';
  import Icon from '../../components/ui/Icon.svelte';
  import { api, unwrap } from '../../api/client';

  interface Node {
    id: string;
    name: string;
    hasChildren: boolean;
    children: string[] | null;
    expanded: boolean;
    loading: boolean;
    failed: boolean;
    parent: string | null;
    level: number;
  }

  let {
    roots,
    currentId,
    ancestors = [],
    onnavigate,
  }: {
    roots: { id: string; name: string }[];
    currentId: string | null;
    ancestors?: string[];
    onnavigate: (id: string) => void;
  } = $props();

  const nodes = new SvelteMap<string, Node>();
  let focusId = $state<string | null>(null);
  const els: Record<string, HTMLElement | null> = $state({});

  async function loadChildren(id: string) {
    const n = nodes.get(id);
    if (!n || n.loading || n.children) return;
    nodes.set(id, { ...n, loading: true, failed: false });
    try {
      const page = await unwrap(api.GET('/items/{item_id}/children', { params: { path: { item_id: id }, query: { kind: 'folder', limit: 200 } } }));
      const kids: string[] = [];
      for (const it of page.items) {
        if (it.kind !== 'folder') continue;
        kids.push(it.id);
        const prev = nodes.get(it.id);
        nodes.set(it.id, {
          id: it.id,
          name: it.name,
          hasChildren: it.has_children ?? true,
          children: prev?.children ?? null,
          expanded: prev?.expanded ?? false,
          loading: false,
          failed: false,
          parent: id,
          level: n.level + 1,
        });
      }
      nodes.set(id, { ...nodes.get(id)!, children: kids, loading: false, hasChildren: kids.length > 0 });
    } catch {
      nodes.set(id, { ...nodes.get(id)!, loading: false, failed: true });
    }
  }

  function setExpanded(id: string, v: boolean) {
    const n = nodes.get(id);
    if (!n) return;
    nodes.set(id, { ...n, expanded: v });
    if (v) void loadChildren(id);
  }

  $effect(() => {
    for (const r of roots) {
      if (!nodes.has(r.id)) {
        nodes.set(r.id, { id: r.id, name: r.name, hasChildren: true, children: null, expanded: true, loading: false, failed: false, parent: null, level: 1 });
        void loadChildren(r.id);
      }
    }
  });

  // Expand the path to the current folder.
  $effect(() => {
    for (const a of ancestors) {
      const n = nodes.get(a);
      if (n && !n.expanded) setExpanded(a, true);
    }
  });

  const visible = $derived.by(() => {
    const out: string[] = [];
    const walk = (id: string) => {
      const n = nodes.get(id);
      if (!n) return;
      out.push(id);
      if (n.expanded && n.children) n.children.forEach(walk);
    };
    roots.forEach((r) => walk(r.id));
    return out;
  });
  const tabStop = $derived(focusId && visible.includes(focusId) ? focusId : currentId && visible.includes(currentId) ? currentId : (visible[0] ?? null));

  function focus(id: string | undefined | null) {
    if (!id) return;
    focusId = id;
    els[id]?.focus();
  }

  function onkeydown(e: KeyboardEvent, id: string) {
    const n = nodes.get(id);
    if (!n) return;
    const i = visible.indexOf(id);
    switch (e.key) {
      case 'ArrowDown':
        focus(visible[i + 1]);
        break;
      case 'ArrowUp':
        focus(visible[i - 1]);
        break;
      case 'ArrowRight':
        if (n.hasChildren && !n.expanded) setExpanded(id, true);
        else if (n.expanded && n.children?.[0]) focus(n.children[0]);
        break;
      case 'ArrowLeft':
        if (n.expanded && n.parent) setExpanded(id, false);
        else focus(n.parent);
        break;
      case 'Home':
        focus(visible[0]);
        break;
      case 'End':
        focus(visible[visible.length - 1]);
        break;
      case 'Enter':
      case ' ':
        onnavigate(id);
        break;
      default:
        return;
    }
    e.preventDefault();
    e.stopPropagation();
  }
</script>

{#snippet branch(id: string)}
  {@const n = nodes.get(id)}
  {#if n}
    {@const cur = id === currentId}
    <li role="treeitem" aria-expanded={n.hasChildren ? n.expanded : undefined} aria-selected={cur} aria-level={n.level}
      bind:this={els[id]} tabindex={id === tabStop ? 0 : -1} onkeydown={(e) => onkeydown(e, id)} onfocus={(e) => { if (e.target === e.currentTarget) focusId = id; }}
      class="outline-none focus-visible:[&>div]:outline-2 focus-visible:[&>div]:outline-focus">
      <div
        class="flex h-7 cursor-pointer items-center gap-1 rounded-sm pr-2 text-sm {cur ? 'bg-accent-soft font-semibold text-accent-ink' : 'text-ink hover:bg-sunken'}"
        style="padding-left:{(n.level - 1) * 14 + 4}px"
        role="presentation"
        onclick={() => {
          focusId = id;
          onnavigate(id);
        }}
      >
        <span
          class="flex size-5 items-center justify-center rounded-xs text-muted {n.hasChildren ? 'hover:bg-line' : 'invisible'}"
          role="presentation"
          onclick={(e) => {
            e.stopPropagation();
            setExpanded(id, !n.expanded);
          }}
        >
          <Icon name={n.expanded ? 'chevron-down' : 'chevron-right'} size={14} />
        </span>
        <Icon name="folder" size={16} class={cur ? 'text-accent' : 'text-muted'} />
        <span class="truncate">{n.name}</span>
      </div>
      {#if n.expanded && n.children && n.children.length}
        <ul role="group">
          {#each n.children as c (c)}{@render branch(c)}{/each}
        </ul>
      {/if}
      {#if n.expanded && n.loading}
        <div class="flex h-7 items-center" style="padding-left:{n.level * 14 + 10}px" aria-hidden="true"><span class="skeleton h-3 w-24 rounded-sm"></span></div>
      {/if}
      {#if n.failed}
        <button class="h-7 text-xs text-danger underline" style="padding-left:{n.level * 14 + 10}px" onclick={() => void loadChildren(id)}>Couldn't load folders. Try again</button>
      {/if}
    </li>
  {/if}
{/snippet}

<ul role="tree" aria-label="Folders" class="flex flex-col gap-px p-2">
  {#each roots as r (r.id)}{@render branch(r.id)}{/each}
</ul>
