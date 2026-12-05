<script lang="ts">
  import { tick } from 'svelte';

  export interface MenuItem {
    label: string;
    run: () => void;
    checked?: boolean;
    danger?: boolean;
    group?: string;
  }
  // "..." menu for an expression row: role=menu, arrows move, Esc closes and refocuses the trigger.
  let { label, items }: { label: string; items: MenuItem[] } = $props();
  let open = $state(false);
  let btn: HTMLButtonElement | null = $state(null);
  let menu: HTMLDivElement | null = $state(null);

  async function toggle() {
    open = !open;
    if (open) {
      await tick();
      menu?.querySelector<HTMLElement>('[role^="menuitem"]')?.focus();
    }
  }
  function close(refocus = true) {
    open = false;
    if (refocus) btn?.focus();
  }
  function onkeydown(e: KeyboardEvent) {
    const els = Array.from(menu?.querySelectorAll<HTMLElement>('[role^="menuitem"]') ?? []);
    const i = els.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      els[(i + 1) % els.length]?.focus();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      els[(i - 1 + els.length) % els.length]?.focus();
    } else if (e.key === 'Tab') close(false);
  }
  function onwindow(e: MouseEvent) {
    if (open && !menu?.contains(e.target as Node) && !btn?.contains(e.target as Node)) open = false;
  }
</script>

<svelte:window onclick={onwindow} />

<div class="relative">
  <button
    bind:this={btn}
    type="button"
    class="u-btn u-btn-ghost h-7 w-7 px-0 text-ink-3"
    aria-label={label}
    aria-haspopup="menu"
    aria-expanded={open}
    onclick={toggle}
  >
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><circle cx="3" cy="7" r="1.2" fill="currentColor" /><circle cx="7" cy="7" r="1.2" fill="currentColor" /><circle cx="11" cy="7" r="1.2" fill="currentColor" /></svg>
  </button>
  {#if open}
    <div bind:this={menu} role="menu" aria-label={label} tabindex="-1" class="absolute right-0 top-8 z-30 w-48 rounded-[10px] border border-line bg-surface p-1 shadow-[var(--shadow-2)]" {onkeydown}>
      {#each items as it, i (it.label + i)}
        {#if it.group && it.group !== items[i - 1]?.group}
          <p class="px-2.5 pb-0.5 pt-1.5 text-2xs font-semibold uppercase tracking-[.06em] text-ink-3" aria-hidden="true">{it.group}</p>
        {/if}
        <button
          type="button"
          role={it.checked != null ? 'menuitemradio' : 'menuitem'}
          aria-checked={it.checked != null ? it.checked : undefined}
          tabindex="-1"
          class="flex w-full items-center justify-between rounded-md px-2.5 py-1.5 text-left hover:bg-surface-2 focus:bg-surface-2 {it.danger ? 'text-danger-ink' : ''}"
          onclick={() => {
            it.run();
            close();
          }}
        >
          {it.label}
          {#if it.checked}<svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M2.5 6.5 5 9l4.5-6" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" /></svg>{/if}
        </button>
      {/each}
    </div>
  {/if}
</div>
