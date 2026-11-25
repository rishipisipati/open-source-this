<script lang="ts">
  // Code-window button grid: instance / toggle buttons, then label groups (outlined label buttons).
  import type { CodeWindow } from '../api/types';
  import { cvar } from '../codes';
  import { mmss } from '../time';
  import Spinner from '../components/Spinner.svelte';

  type Running = { start_ms: number };
  let {
    win,
    counts = new Map(),
    running = new Map(),
    pending = new Set(),
    flash = null,
    shake = null,
    activeLabels = new Set(),
    now = 0,
    readonly = false,
    onpress,
  }: {
    win: CodeWindow;
    counts?: Map<number, number>;
    running?: Map<number, Running>;
    pending?: Set<number>;
    flash?: number | null;
    shake?: number | null;
    activeLabels?: Set<number>;
    now?: number;
    readonly?: boolean;
    onpress?: (id: number) => void;
  } = $props();

  const uid = $props.id();
  const KIND_WORD = { instance: 'instance code', toggle: 'toggle code' } as const;
</script>

{#snippet glyph(kind: 'instance' | 'toggle' | 'label')}
  <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true" class="opacity-70">
    {#if kind === 'instance'}<path d="M6 2v8" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
    {:else if kind === 'toggle'}<rect x="1" y="3.5" width="10" height="5" rx="2.5" fill="none" stroke="currentColor" stroke-width="1.5" /><circle cx="8.5" cy="6" r="1.5" fill="currentColor" />
    {:else}<path d="M1.5 2h5l4 4-4 4h-5z" fill="none" stroke="currentColor" stroke-width="1.5" />{/if}
  </svg>
{/snippet}

<div class="flex flex-col gap-1" data-testid="code-grid">
  {#if win.buttons.length}
    <h3 class="u-section-h mt-1">Events</h3>
    <div class="grid gap-1.5" style="grid-template-columns: repeat(auto-fill, minmax(112px, 1fr))">
      {#each win.buttons as b (b.id ?? b.name)}
        {@const id = b.id ?? 0}
        {@const run = running.get(id)}
        {@const n = counts.get(id) ?? 0}
        <button
          type="button"
          class="h-code relative flex h-[52px] flex-col justify-between rounded-sm px-2 py-1.5 text-left {flash === id ? 'h-flash' : ''} {shake === id ? 'h-shake' : ''} {run ? 'ring-2 ring-inset ring-playhead' : ''}"
          style={cvar(b.color_token)}
          aria-pressed={b.kind === 'toggle' ? Boolean(run) : undefined}
          aria-keyshortcuts={b.hotkey ?? undefined}
          aria-describedby="{uid}-d{id}"
          aria-disabled={readonly ? 'true' : undefined}
          tabindex={readonly ? -1 : undefined}
          data-button-id={id}
          onclick={() => !readonly && onpress?.(id)}
        >
          <span class="line-clamp-2 pr-8 text-sm font-semibold leading-tight">{b.name}</span>
          <span class="absolute right-1.5 top-1.5 flex items-center gap-1" aria-hidden="true">
            {#if n}<span class="num text-2xs opacity-80">x{n}</span>{/if}
            {#if pending.has(id)}<Spinner size={12} />{:else}{@render glyph(b.kind)}{/if}
          </span>
          <span class="flex items-center justify-end gap-1" aria-hidden="true">
            {#if run}
              <i class="h-pulse inline-block h-1.5 w-1.5 rounded-full bg-playhead" aria-hidden="true"></i>
              <span class="num h-chip">{mmss(Math.max(0, now - run.start_ms))}</span>
            {:else if b.hotkey}
              <span class="h-chip">{b.hotkey}</span>
            {/if}
          </span>
        </button>
        <span id="{uid}-d{id}" class="hidden">{KIND_WORD[b.kind]}{b.hotkey ? `, hotkey ${b.hotkey}` : ''}, {n} so far{run ? ', running' : ''}</span>
      {/each}
    </div>
  {/if}
  {#each win.label_groups as g (g.id ?? g.name)}
    <h3 class="u-section-h">{g.name}</h3>
    <div class="grid gap-1.5" style="grid-template-columns: repeat(auto-fill, minmax(112px, 1fr))">
      {#each g.labels as l (l.id ?? l.name)}
        {@const id = l.id ?? 0}
        {@const on = activeLabels.has(id)}
        <button
          type="button"
          class="{on ? 'h-code' : 'h-code-outline'} relative flex h-[52px] flex-col justify-between rounded-sm px-2 py-1.5 text-left {flash === id ? 'h-flash' : ''} {shake === id ? 'h-shake' : ''}"
          style={cvar(l.color_token)}
          aria-pressed={on}
          aria-keyshortcuts={l.hotkey ?? undefined}
          aria-describedby="{uid}-d{id}"
          aria-disabled={readonly ? 'true' : undefined}
          tabindex={readonly ? -1 : undefined}
          data-button-id={id}
          onclick={() => !readonly && onpress?.(id)}
        >
          <span class="line-clamp-2 pr-5 text-sm font-semibold leading-tight">{l.name}</span>
          <span class="absolute right-1.5 top-1.5" aria-hidden="true">{#if pending.has(id)}<Spinner size={12} />{:else}{@render glyph('label')}{/if}</span>
          {#if l.hotkey}<span class="flex justify-end" aria-hidden="true"><span class="h-chip {on ? '' : 'h-outline-chip'}">{l.hotkey}</span></span>{/if}
        </button>
        <span id="{uid}-d{id}" class="hidden">label in {g.name}{l.hotkey ? `, hotkey ${l.hotkey}` : ''}</span>
      {/each}
    </div>
  {/each}
  {#if !win.buttons.length && !win.label_groups.length}
    <p class="py-6 text-center text-ink-2">This window has no buttons. Add some in the editor.</p>
  {/if}
</div>
