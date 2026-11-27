<script lang="ts" module>
  export type RowStatus = 'saving' | 'saved' | 'failed';
</script>

<script lang="ts">
  import { tick } from 'svelte';
  import type { Member, Tag } from '../api/types';
  import { TAGS } from '../api/types';
  import { memberBg, memberText } from '../visual';

  // Tags x members, values 0..3. Roving tabindex; arrows move, 0-3 set, +/- or Space cycle, Home/End.
  let {
    members,
    onchange,
    status = {},
    onretry,
  }: {
    members: Member[];
    onchange: (memberId: number, tag: Tag, value: number) => void;
    status?: Partial<Record<Tag, RowStatus>>;
    onretry?: (tag: Tag) => void;
  } = $props();

  let r = $state(0);
  let c = $state(0);
  let table: HTMLTableElement | null = $state(null);
  const val = (m: Member, t: Tag) => m.interests[t] ?? 0;

  async function focusCell(nr: number, nc: number) {
    r = Math.max(0, Math.min(TAGS.length - 1, nr));
    c = Math.max(0, Math.min(members.length - 1, nc));
    await tick();
    table?.querySelector<HTMLElement>(`[data-cell="${r}-${c}"]`)?.focus();
  }
  function set(ri: number, ci: number, v: number) {
    const m = members[ci];
    const t = TAGS[ri];
    if (!m || !t || val(m, t) === v) return;
    onchange(m.id, t, v);
  }
  function onkeydown(e: KeyboardEvent, ri: number, ci: number) {
    const m = members[ci]!;
    const t = TAGS[ri]!;
    const k = e.key;
    let done = true;
    if (k === 'ArrowUp') void focusCell(ri - 1, ci);
    else if (k === 'ArrowDown') void focusCell(ri + 1, ci);
    else if (k === 'ArrowLeft') void focusCell(ri, ci - 1);
    else if (k === 'ArrowRight') void focusCell(ri, ci + 1);
    else if (k === 'Home') void focusCell(ri, 0);
    else if (k === 'End') void focusCell(ri, members.length - 1);
    else if (/^[0-3]$/.test(k)) set(ri, ci, Number(k));
    else if (k === '+' || k === '=' || k === ' ') set(ri, ci, (val(m, t) + 1) % 4);
    else if (k === '-') set(ri, ci, Math.max(0, val(m, t) - 1));
    else done = false;
    if (done) {
      e.preventDefault();
      e.stopPropagation();
    }
  }
</script>

<div class="max-h-[32rem] overflow-auto rounded-md border border-line bg-surface">
  <table bind:this={table} role="grid" aria-label="Interests" class="w-full border-separate border-spacing-0 text-sm">
    <thead>
      <tr>
        <th scope="col" class="sticky left-0 top-0 z-20 h-9 border-b border-line-strong bg-surface px-3 text-left text-xs font-semibold text-ink-2">Interest</th>
        {#each members as m (m.id)}
          <th scope="col" class="sticky top-0 z-10 border-b border-line-strong bg-surface px-3 text-left text-xs font-semibold {memberText(m.color_index)}">{m.name}</th>
        {/each}
        <th scope="col" class="sticky top-0 z-10 border-b border-line-strong bg-surface px-3"><span class="sr-only">Save status</span></th>
      </tr>
    </thead>
    <tbody>
      {#each TAGS as t, ri (t)}
        <tr>
          <th scope="row" class="sticky left-0 z-10 h-9 border-b border-line bg-surface px-3 text-left font-medium">{t}</th>
          {#each members as m, ci (m.id)}
            {@const v = val(m, t)}
            <td
              role="gridcell"
              data-cell="{ri}-{ci}"
              tabindex={r === ri && c === ci ? 0 : -1}
              aria-label="{m.name}, {t}: {v} of 3"
              class="border-b border-line px-3 outline-offset-[-2px]"
              onkeydown={(e) => onkeydown(e, ri, ci)}
              onfocus={() => {
                r = ri;
                c = ci;
              }}
            >
              <span class="flex gap-0.5" aria-hidden="true">
                {#each [1, 2, 3] as s (s)}
                  <button
                    type="button"
                    tabindex="-1"
                    aria-label="Set {s}"
                    class="h-3.5 w-5 rounded-xs border border-line-strong {s <= v ? memberBg(m.color_index) : 'bg-surface-3'}"
                    onclick={() => {
                      r = ri;
                      c = ci;
                      set(ri, ci, v === s ? s - 1 : s);
                    }}
                  ></button>
                {/each}
              </span>
            </td>
          {/each}
          <td class="border-b border-line px-3 text-right">
            {#if status[t] === 'saved'}
              <span class="num text-2xs text-ink-3">Saved</span>
            {:else if status[t] === 'saving'}
              <span class="num text-2xs text-ink-3">Saving</span>
            {:else if status[t] === 'failed'}
              <button type="button" class="text-2xs font-semibold text-danger-ink underline" onclick={() => onretry?.(t)}>Not saved. Retry</button>
            {/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>
</div>
