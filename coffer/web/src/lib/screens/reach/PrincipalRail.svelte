<script lang="ts">
  import type { Principal } from '../../api/types';
  import { principalKind, type PrincipalKindUI } from '../../format';
  import PrincipalChip from '../../components/ui/PrincipalChip.svelte';

  let {
    principals,
    loading,
    failed,
    subjectId,
    pickedId,
    draggingId,
    filter = $bindable(''),
    filterInput = $bindable(null),
    onfilter,
    onselect,
    onpick,
    ondragstart,
    onretry,
  }: {
    principals: Principal[];
    loading: boolean;
    failed: boolean;
    subjectId: string | null;
    pickedId: string | null;
    draggingId: string | null;
    filter?: string;
    filterInput?: HTMLInputElement | null;
    onfilter: (q: string) => void;
    onselect: (p: Principal) => void;
    onpick: (p: Principal) => void;
    ondragstart: (e: PointerEvent, p: Principal) => void;
    onretry: () => void;
  } = $props();

  const SECTIONS: { kind: PrincipalKindUI; title: string }[] = [
    { kind: 'group', title: 'Groups' },
    { kind: 'guest', title: 'Guests' },
    { kind: 'agent', title: 'Agents' },
    { kind: 'person', title: 'People' },
  ];
  const grouped = $derived(SECTIONS.map((s) => ({ ...s, items: principals.filter((p) => principalKind(p) === s.kind) })));
  const order = $derived(grouped.flatMap((g) => g.items));
  let focusId = $state<string | null>(null);
  const tabStop = $derived(focusId && order.some((p) => p.id === focusId) ? focusId : (subjectId ?? order[0]?.id ?? null));
  const els: Record<string, HTMLElement | null> = $state({});

  function move(id: string, d: number) {
    const i = order.findIndex((p) => p.id === id);
    const n = order[Math.max(0, Math.min(order.length - 1, i + d))];
    if (n) {
      focusId = n.id;
      els[n.id]?.focus();
    }
  }

  function onkeydown(e: KeyboardEvent, p: Principal) {
    if (e.key === 'ArrowDown') move(p.id, 1);
    else if (e.key === 'ArrowUp') move(p.id, -1);
    else if (e.key === 'Home') move(p.id, -order.length);
    else if (e.key === 'End') move(p.id, order.length);
    else if (e.key === ' ') onpick(p);
    else if (e.key === 'Enter') onselect(p);
    else if (e.key === '/') filterInput?.focus();
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<aside class="flex w-60 shrink-0 flex-col overflow-hidden border-r border-line bg-surface" aria-label="Principal rail">
  <div class="p-3 pb-1">
    <label for="principal-filter" class="sr-only">Filter principals</label>
    <input
      id="principal-filter"
      bind:this={filterInput}
      type="search"
      placeholder="Filter principals"
      bind:value={filter}
      oninput={() => onfilter(filter)}
      onkeydown={(e) => {
        if (e.key === 'ArrowDown' && order[0]) {
          e.preventDefault();
          focusId = order[0].id;
          els[order[0].id]?.focus();
        }
      }}
      class="h-control w-full rounded-md border border-line-strong bg-raised px-2.5 text-sm placeholder:text-faint"
    />
  </div>
  <div class="min-h-0 flex-1 overflow-y-auto px-3 pb-3">
    {#if loading && principals.length === 0}
      <div class="flex flex-col gap-2 pt-3" aria-hidden="true">
        {#each [60, 45, 70, 50, 40, 65] as w, i (i)}<span class="skeleton h-7 rounded-pill" style="width:{w}%"></span>{/each}
      </div>
    {:else if failed}
      <p role="alert" class="pt-3 text-sm text-danger">Couldn't load principals. <button class="underline" onclick={onretry}>Try again</button></p>
    {:else if principals.length === 0}
      <p class="pt-3 text-sm text-muted">No one matches “{filter}”.</p>
    {/if}
    {#each grouped as g (g.kind)}
      {#if g.items.length}
        <details open class="group mt-3">
          <summary class="flex h-7 cursor-pointer list-none items-center justify-between text-2xs font-semibold tracking-wider text-muted uppercase">
            <span>{g.title}</span><span class="font-mono tracking-normal">{g.items.length}</span>
          </summary>
          <ul role="listbox" aria-label={g.title} class="mt-1 flex flex-col items-start gap-1">
            {#each g.items as p (p.id)}
              <li
                bind:this={els[p.id]}
                role="option"
                aria-selected={p.id === subjectId}
                aria-roledescription="draggable principal"
                aria-describedby="rail-help"
                tabindex={p.id === tabStop ? 0 : -1}
                class="max-w-full touch-none rounded-pill"
                onfocus={() => (focusId = p.id)}
                onkeydown={(e) => onkeydown(e, p)}
                onpointerdown={(e) => {
                  if (e.button === 0) ondragstart(e, p);
                }}
                onclick={() => onselect(p)}
                ondragstart={(e) => e.preventDefault()}
              >
                <PrincipalChip
                  kind={principalKind(p)}
                  name={p.name}
                  count={p.kind === 'group' ? (p.member_count ?? null) : null}
                  selected={p.id === subjectId}
                  picked={p.id === pickedId}
                  dimmed={p.id === draggingId}
                />
              </li>
            {/each}
          </ul>
        </details>
      {/if}
    {/each}
    <p id="rail-help" class="sr-only">Enter shows this principal's reach. Space picks it up to preview a grant: move to a folder tile and press Enter.</p>
  </div>
</aside>
