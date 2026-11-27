<script lang="ts">
  // Keyboard alternative to the canvas: every step in a table, with the same counts and actions.
  import { tick } from 'svelte';
  import type { NodeType, Port, SimulationResult } from '../api/types';
  import { int } from '../format';
  import type { Editor } from './editor.svelte';
  import { META, NODE_TYPES, flowOrder, portLabel, subtitle } from './graph';
  import NodeIcon from './NodeIcon.svelte';

  let {
    ed,
    sim,
    issues,
    names,
    onedit,
    onconnect,
    onstatus,
  }: {
    ed: Editor;
    sim: SimulationResult | null;
    issues: Map<string, string[]>;
    names: { segment: (id: number) => string | undefined; template: (id: number) => string | undefined };
    onedit: (id: string) => void;
    onconnect: (id: string, port?: Port | null) => void;
    onstatus: (m: string) => void;
  } = $props();

  let menu = $state<string | null>(null);
  let addFor = $state<string | null>(null);
  const rows = $derived(flowOrder(ed.graph.nodes));
  const stats = $derived(new Map((sim?.nodes ?? []).map((n) => [n.node_id, n])));

  function close() {
    menu = null;
    addFor = null;
  }
  function focusMenu(node: HTMLElement) {
    node.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
  }
  function onMenuKey(e: KeyboardEvent, id: string) {
    const items = Array.from((e.currentTarget as HTMLElement).querySelectorAll<HTMLElement>('[role="menuitem"]'));
    const i = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowDown') { e.preventDefault(); items[(i + 1) % items.length]?.focus(); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); items[(i - 1 + items.length) % items.length]?.focus(); }
    else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(); document.getElementById(`menu-btn-${id}`)?.focus(); }
  }
  function addAfter(id: string, t: NodeType) {
    const n = ed.add(t, undefined, id);
    close();
    if (n) onstatus(`Added ${n.title} after ${ed.node(id)?.title}.`);
  }
</script>

<svelte:window onclick={(e) => { if (menu && !(e.target as Element).closest('[data-row-menu]')) close(); }} />

<div class="min-h-0 flex-1 overflow-auto bg-bg p-4">
  <div class="u-card">
    <table class="u-table">
      <caption class="sr-only">Journey steps in flow order</caption>
      <thead><tr><th scope="col">Step</th><th scope="col">Type</th><th scope="col">Rule</th><th scope="col" class="text-right">Entered</th><th scope="col">Next steps</th><th scope="col"><span class="sr-only">Actions</span></th></tr></thead>
      <tbody>
        {#each rows as n (n.id)}
          {@const s = stats.get(n.id)}
          {@const bad = issues.get(n.id)}
          <tr aria-selected={ed.selection?.kind === 'node' && ed.selection.id === n.id}>
            <td class="font-medium">
              <button type="button" class="rounded-sm text-left hover:underline" onclick={() => onedit(n.id)}>{n.title}</button>
              {#if bad}<span class="ml-1 text-xs text-danger-ink">({bad.join('; ')})</span>{/if}
            </td>
            <td><span class="inline-flex items-center gap-1.5"><NodeIcon type={n.type} />{META[n.type].label}</span></td>
            <td class="text-ink-2">{subtitle(n, names)}</td>
            <td class="num r">{s ? int(s.entered) : '–'}</td>
            <td class="text-ink-2">
              {#each META[n.type].ports as p, i (p)}
                {@const e = ed.graph.edges.find((x) => x.from === n.id && x.port === p)}
                {@const es = sim?.edges.find((x) => x.from === n.id && x.port === p)}
                {#if i > 0}, {/if}{portLabel(n, p) ? `${portLabel(n, p)}: ` : ''}{e ? (ed.node(e.to)?.title ?? e.to) : 'not connected'}{#if es}<span class="num text-ink-3"> ({int(es.count)})</span>{/if}
              {:else}<span class="text-ink-3">end</span>{/each}
            </td>
            <td class="r">
              <div class="relative inline-block" data-row-menu>
                <button
                  id="menu-btn-{n.id}"
                  type="button"
                  class="u-btn u-btn-ghost h-7 px-2"
                  aria-haspopup="menu"
                  aria-expanded={menu === n.id}
                  aria-label="Actions for {n.title}"
                  onclick={() => { menu = menu === n.id ? null : n.id; addFor = null; }}
                >•••</button>
                {#if menu === n.id}
                  <div role="menu" tabindex="-1" aria-label="Actions for {n.title}" class="absolute right-0 top-8 z-20 w-52 rounded-md border border-line bg-surface p-1 text-left shadow-[var(--shadow-2)]" use:focusMenu onkeydown={(e) => onMenuKey(e, n.id)}>
                    {#if addFor === n.id}
                      {#each NODE_TYPES.filter((m) => m.type !== 'entry') as m (m.type)}
                        <button role="menuitem" type="button" class="flex w-full items-center gap-2 rounded-sm px-2.5 py-1.5 hover:bg-surface-2" onclick={() => addAfter(n.id, m.type)}><NodeIcon type={m.type} />{m.label}</button>
                      {/each}
                    {:else}
                      <button role="menuitem" type="button" class="w-full rounded-sm px-2.5 py-1.5 text-left hover:bg-surface-2" onclick={() => { close(); onedit(n.id); }}>Edit</button>
                      {#if META[n.type].ports.length && !ed.readOnly}
                        <button role="menuitem" type="button" class="w-full rounded-sm px-2.5 py-1.5 text-left hover:bg-surface-2" onclick={() => { close(); onconnect(n.id); }}>Connect output to...</button>
                        <button role="menuitem" type="button" class="w-full rounded-sm px-2.5 py-1.5 text-left hover:bg-surface-2" onclick={() => { const e = ed.edgesFrom(n.id)[0]; close(); onconnect(n.id, e?.port ?? null); }}>Disconnect</button>
                        <button role="menuitem" type="button" class="w-full rounded-sm px-2.5 py-1.5 text-left hover:bg-surface-2" onclick={(e) => { e.stopPropagation(); addFor = n.id; void tick().then(() => (document.querySelector('[role=menu] [role=menuitem]') as HTMLElement | null)?.focus()); }}>Add step after...</button>
                      {/if}
                      {#if !ed.readOnly}
                        <button role="menuitem" type="button" class="w-full rounded-sm px-2.5 py-1.5 text-left text-danger-ink hover:bg-danger-soft" onclick={() => { close(); ed.selection = { kind: 'node', id: n.id }; ed.deleteSelection(); onstatus(`Deleted ${n.title}.`); }}>Delete</button>
                      {/if}
                    {/if}
                  </div>
                {/if}
              </div>
            </td>
          </tr>
        {:else}
          <tr><td colspan="6" class="py-6 text-center text-ink-2">No steps yet. Press A to add one.</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
</div>
