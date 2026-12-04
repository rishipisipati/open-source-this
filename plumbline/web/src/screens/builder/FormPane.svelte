<script lang="ts">
  import { SvelteSet } from 'svelte/reactivity';
  import { domainDot } from '../../lib/session.svelte';
  import { f2, pct } from '../../lib/format';
  import { announce } from '../../lib/ui.svelte';
  import Button from '../../lib/components/Button.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import Kbd from '../../lib/components/Kbd.svelte';
  import Skeleton from '../../lib/components/Skeleton.svelte';
  import type { BuilderState, Section } from './builder.svelte';

  interface Props {
    b: BuilderState;
    dragId: number | null;
    ondragitem: (id: number | null) => void;
    loading: boolean;
  }
  let { b, dragId, ondragitem, loading }: Props = $props();

  const COLLAPSE_AT = 5;
  const SHOW = 3;
  const expanded = new SvelteSet<number>();
  let focusId = $state<number | null>(null);
  let drop = $state<{ key: number; index: number } | null>(null);
  let paneEl = $state<HTMLElement | null>(null);

  const secKey = (s: Section) => s.domain?.id ?? -1;
  const isOpen = (s: Section) => s.ids.length < COLLAPSE_AT || expanded.has(secKey(s));
  const visible = (s: Section) => (isOpen(s) ? s.ids : s.ids.slice(0, SHOW));
  const visibleIds = $derived(b.sections.flatMap((s) => visible(s)));

  export function focus() {
    const id = focusId !== null && b.idSet.has(focusId) ? focusId : visibleIds[0];
    if (id !== undefined) focusRow(id);
    else paneEl?.focus();
  }
  export function focusRow(id: number) {
    const sec = b.sections.find((s) => s.ids.includes(id));
    if (sec && !visible(sec).includes(id)) expanded.add(secKey(sec));
    focusId = id;
    queueMicrotask(() => {
      const el = paneEl?.querySelector<HTMLElement>(`[data-row="${id}"]`);
      el?.focus();
      el?.scrollIntoView({ block: 'nearest' });
    });
  }

  function rowKey(e: KeyboardEvent, id: number) {
    if (e.target !== e.currentTarget) return;
    const i = visibleIds.indexOf(id);
    if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault();
      b.moveBy(id, e.key === 'ArrowUp' ? -1 : 1);
      focusRow(id);
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === 'j' || e.key === 'ArrowDown') {
      e.preventDefault();
      if (visibleIds[i + 1] !== undefined) focusRow(visibleIds[i + 1]);
    } else if (e.key === 'k' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (i > 0) focusRow(visibleIds[i - 1]);
    } else if ((e.key === 'x' || e.key === 'Delete' || e.key === 'Backspace') && !b.locked) {
      e.preventDefault();
      const next = visibleIds[i + 1] ?? visibleIds[i - 1];
      b.remove(id);
      if (next !== undefined) focusRow(next);
      else paneEl?.focus();
    }
  }

  // ---- drag and drop ----
  function overSection(e: DragEvent, s: Section) {
    if (dragId === null || b.locked) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.dataTransfer) e.dataTransfer.dropEffect = b.idSet.has(dragId) ? 'move' : 'copy';
    const rows = Array.from((e.currentTarget as HTMLElement).querySelectorAll<HTMLElement>('[data-row]'));
    let index = 0;
    for (const r of rows) {
      const box = r.getBoundingClientRect();
      if (e.clientY > box.top + box.height / 2) index++;
    }
    if (!isOpen(s) && index >= SHOW) index = s.ids.length;
    drop = { key: secKey(s), index };
  }
  function dropOnSection(e: DragEvent, s: Section) {
    if (dragId === null || b.locked) return;
    e.preventDefault();
    e.stopPropagation();
    const id = dragId;
    const index = drop?.key === secKey(s) ? drop.index : s.ids.length;
    finish(id, s, index);
  }
  function finish(id: number, s: Section | null, index: number) {
    drop = null;
    ondragitem(null);
    const it = b.items.get(id);
    if (!it) return;
    const own = s && s.domain?.id === it.domain_id;
    if (b.idSet.has(id)) {
      if (own) b.moveTo(id, index > s.ids.indexOf(id) ? index - 1 : index);
      else announce(`${it.code} belongs to ${b.domainOf(id)?.name ?? 'another domain'} and stays in that section.`);
      return;
    }
    if (b.add(id, own ? index : undefined) && !own && s) {
      announce(`${it.code} belongs to ${b.domainOf(id)?.name}; placed in that section.`);
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<section
  bind:this={paneEl}
  aria-label="Form by domain"
  tabindex="-1"
  class="flex min-h-0 flex-col bg-bg outline-none"
  data-pane="form"
  ondragover={(e) => {
    if (dragId !== null && !b.locked) e.preventDefault();
  }}
  ondrop={(e) => {
    if (dragId === null || b.locked) return;
    e.preventDefault();
    finish(dragId, null, 0);
  }}
  ondragleave={(e) => {
    if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node)) drop = null;
  }}
>
  <div class="flex h-[52px] shrink-0 items-center justify-between px-6">
    <h2 class="caps">Form by domain</h2>
    {#if !b.locked}
      <p class="flex items-center gap-1 text-sm text-fg-muted">Drag items, or <Kbd>j</Kbd><Kbd>k</Kbd> <Kbd>x</Kbd> remove · <Kbd>Alt</Kbd>+<Kbd>↑↓</Kbd> reorder</p>
    {:else}
      <p class="flex items-center gap-1.5 text-sm text-fg-muted"><Icon name="check" size={14} />Published. Items and cut score are locked.</p>
    {/if}
  </div>
  <div class="min-h-0 flex-1 overflow-y-auto px-6 pb-6">
    {#if loading}
      <div class="flex flex-col gap-4" aria-busy="true" aria-label="Loading form">
        {#each [0, 1, 2] as i (i)}<div class="rounded-md border border-border bg-surface p-3"><Skeleton w="35%" h={16} /><div class="mt-3 flex flex-col gap-2"><Skeleton /><Skeleton /><Skeleton /></div></div>{/each}
      </div>
    {:else if b.ids.length === 0}
      <div class="rounded-md border border-dashed border-border-strong bg-surface {dragId !== null ? 'border-accent bg-accent-soft' : ''}">
        <EmptyState title="This form has no items" body="Add items from the bank with a, or let Auto-fill pick them for you.">
          {#snippet action()}{#if !b.locked}<Button variant="primary" icon="sparkle" onclick={() => b.autofill()}>Auto-fill</Button>{/if}{/snippet}
        </EmptyState>
      </div>
    {:else}
      <div class="flex flex-col gap-4">
        {#each b.sections as s (secKey(s))}
          {@const bp = b.evaluation?.blueprint.find((r) => r.domain_id === s.domain?.id)}
          {@const target = bp?.target_count}
          {@const ok = target === undefined || target === s.ids.length}
          <div
            class="overflow-hidden rounded-md border bg-surface {drop?.key === secKey(s) ? 'border-accent' : 'border-border'}"
            role="group"
            aria-labelledby="sec-{secKey(s)}"
            ondragover={(e) => overSection(e, s)}
            ondrop={(e) => dropOnSection(e, s)}
          >
            <div class="flex h-11 items-center gap-2.5 border-b border-border bg-surface-2 px-4">
              <span class="size-2.5 rounded-xs {domainDot(s.domain?.position)}" aria-hidden="true"></span>
              <h3 id="sec-{secKey(s)}" class="text-base font-semibold text-fg">{s.domain?.name ?? 'Other'}</h3>
              {#if s.domain}<span class="text-sm text-fg-muted">{pct(s.domain.weight)} weight</span>{/if}
              <span class="num ml-auto text-base font-semibold {ok ? 'text-accent-fg' : 'text-warning-fg'}" aria-label="{s.ids.length} of {target ?? 'unknown'} items">
                {s.ids.length} / {target ?? '–'}
              </span>
            </div>
            <ul role="list" aria-roledescription="sortable" aria-label="{s.domain?.name ?? 'Other'} items" class="relative">
              {#each visible(s) as id, i (id)}
                {@const it = b.items.get(id)}
                {@const enemies = b.enemyOf.get(id)}
                {@const reason = b.reasons.get(id)}
                {#if drop?.key === secKey(s) && drop.index === i}
                  <li aria-hidden="true" class="relative h-0"><span class="absolute -top-px right-2 left-2 z-[1] h-0.5 rounded-full bg-accent"></span></li>
                {/if}
                <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
                <li
                  data-row={id}
                  tabindex={focusId === id || (focusId === null && visibleIds[0] === id) ? 0 : -1}
                  aria-label="{s.offset + i + 1}. {it?.code ?? id}{enemies ? ', enemy conflict' : ''}"
                  aria-describedby={reason ? `why-${id}` : undefined}
                  draggable={!b.locked}
                  class="group relative flex h-[47px] items-center gap-3 border-b border-border pr-3 pl-2 text-base outline-none last:border-b-0 focus-visible:shadow-[inset_0_0_0_2px_var(--ring)] {enemies
                    ? 'bg-danger-soft before:absolute before:inset-y-0 before:left-0 before:w-0.5 before:bg-danger'
                    : focusId === id
                      ? 'bg-accent-soft/60'
                      : 'hover:bg-surface-2'} {dragId === id ? 'opacity-40' : ''}"
                  onfocus={() => (focusId = id)}
                  onkeydown={(e) => rowKey(e, id)}
                  ondragstart={(e) => {
                    e.dataTransfer?.setData('text/plain', it?.code ?? String(id));
                    if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
                    ondragitem(id);
                    announce(`Picked up ${it?.code}. Position ${i + 1} of ${s.ids.length} in ${s.domain?.name ?? 'section'}.`);
                  }}
                  ondragend={() => {
                    ondragitem(null);
                    drop = null;
                  }}
                >
                  <span class="flex w-5 justify-center text-fg-subtle {b.locked ? 'invisible' : 'cursor-grab'}" aria-hidden="true"><Icon name="grip" stroke={3} /></span>
                  <span class="num w-6 text-right text-sm text-fg-muted">{s.offset + i + 1}</span>
                  <span class="num text-sm font-medium text-fg">{it?.code ?? '#' + id}</span>
                  <span class="min-w-0 flex-1 truncate text-fg">{it?.stem_preview ?? ''}</span>
                  {#if enemies}<span class="num shrink-0 text-xs font-semibold text-danger-fg">enemy {enemies.map((e) => b.code(e)).join(', ')}</span>{/if}
                  {#if reason}
                    <span class="relative shrink-0 text-accent-fg" aria-hidden="true">
                      <Icon name="sparkle" size={14} />
                    </span>
                    <span
                      id="why-{id}"
                      role="tooltip"
                      class="pointer-events-none absolute top-full right-16 z-10 mt-1 hidden max-w-sm rounded-md border border-border bg-surface px-3 py-2 text-xs text-fg shadow-md group-hover:block group-focus:block"
                      >Why: {reason}</span
                    >
                  {/if}
                  <span class="num w-11 text-right text-sm {it?.stats_estimated ? 'text-fg-subtle italic' : 'text-fg'}">{f2(it?.p)}</span>
                  <span class="num w-11 text-right text-sm {it?.stats_estimated ? 'text-fg-subtle italic' : 'text-fg'}">{f2(it?.r_pb)}</span>
                  {#if !b.locked}
                    <button
                      type="button"
                      tabindex="-1"
                      aria-label="Remove {it?.code}"
                      title="Remove (x)"
                      class="flex size-7 items-center justify-center rounded-md text-fg-muted hover:bg-danger-soft hover:text-danger-fg"
                      onclick={() => b.remove(id)}><Icon name="x" /></button
                    >
                  {/if}
                </li>
              {/each}
              {#if drop?.key === secKey(s) && drop.index >= visible(s).length}
                <li aria-hidden="true" class="relative h-0"><span class="absolute -top-px right-2 left-2 z-[1] h-0.5 rounded-full bg-accent"></span></li>
              {/if}
              {#if s.ids.length === 0}
                <li class="px-4 py-3 text-sm text-fg-muted">No items yet. Drop or add {s.domain?.name ?? ''} items here.</li>
              {/if}
            </ul>
            {#if s.ids.length >= COLLAPSE_AT}
              <button
                type="button"
                class="flex h-11 w-full items-center border-t border-border pl-[76px] text-left text-sm text-fg-muted hover:bg-surface-2 hover:text-fg"
                aria-expanded={isOpen(s)}
                onclick={() => (isOpen(s) ? expanded.delete(secKey(s)) : expanded.add(secKey(s)))}
              >
                {isOpen(s) ? 'Show fewer' : `${s.ids.length - SHOW} more items`}
              </button>
            {/if}
          </div>
        {/each}
      </div>
    {/if}
  </div>
</section>
