<script lang="ts">
  // Overflow menu for a row: menu button + role="menu" with arrow-key navigation.
  import { tick } from 'svelte';
  type Item = { label: string; run: () => void; danger?: boolean };
  let { label, items }: { label: string; items: Item[] } = $props();
  let open = $state(false);
  let btn: HTMLButtonElement | null = $state(null);
  let menu: HTMLDivElement | null = $state(null);
  const uid = $props.id();

  async function show() {
    open = true;
    await tick();
    menu?.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
  }
  function close(refocus = true) {
    open = false;
    if (refocus) btn?.focus();
  }
  function onkey(e: KeyboardEvent) {
    const els = Array.from(menu?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? []);
    const i = els.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowDown') els[(i + 1) % els.length]?.focus();
    else if (e.key === 'ArrowUp') els[(i - 1 + els.length) % els.length]?.focus();
    else if (e.key === 'Escape') close();
    else if (e.key === 'Tab') close(false);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<svelte:window onclick={(e) => open && !(e.target as Element).closest(`[data-menu="${uid}"]`) && close(false)} />

<span class="relative inline-block" data-menu={uid}>
  <button
    bind:this={btn}
    type="button"
    class="u-btn u-btn-ghost h-7 w-7"
    aria-label={label}
    aria-haspopup="menu"
    aria-expanded={open}
    onclick={(e) => {
      e.stopPropagation();
      if (open) close();
      else void show();
    }}
    onkeydown={(e) => e.key === 'Enter' && e.stopPropagation()}
  >
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><circle cx="3" cy="7" r="1.3" fill="currentColor" /><circle cx="7" cy="7" r="1.3" fill="currentColor" /><circle cx="11" cy="7" r="1.3" fill="currentColor" /></svg>
  </button>
  {#if open}
    <div bind:this={menu} role="menu" aria-label={label} tabindex="-1" class="absolute right-0 top-8 z-30 w-40 rounded-md border border-line bg-surface p-1 text-left shadow-[var(--shadow-2)]" onkeydown={onkey}>
      {#each items as it (it.label)}
        <button
          type="button"
          role="menuitem"
          tabindex="-1"
          class="w-full rounded-sm px-2.5 py-1.5 text-left hover:bg-surface-2 focus:bg-surface-2 {it.danger ? 'text-danger-ink' : ''}"
          onclick={(e) => {
            e.stopPropagation();
            close();
            it.run();
          }}>{it.label}</button
        >
      {/each}
    </div>
  {/if}
</span>
