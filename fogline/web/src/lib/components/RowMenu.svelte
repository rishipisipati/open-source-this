<script lang="ts">
  import Icon from './Icon.svelte';

  interface Props {
    label: string;
    items: { label: string; danger?: boolean; run: () => void }[];
  }
  let { label, items }: Props = $props();
  let open = $state(false);
  let btn: HTMLButtonElement | undefined = $state();
  let menu: HTMLDivElement | undefined = $state();

  $effect(() => {
    if (!open) return;
    menu?.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
    const away = (e: PointerEvent) => {
      if (!menu?.contains(e.target as Node) && !btn?.contains(e.target as Node)) open = false;
    };
    document.addEventListener('pointerdown', away);
    return () => document.removeEventListener('pointerdown', away);
  });

  function key(e: KeyboardEvent) {
    const els = [...(menu?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];
    const i = els.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      open = false;
      btn?.focus();
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const n = (i + (e.key === 'ArrowDown' ? 1 : -1) + els.length) % els.length;
      els[n]?.focus();
    } else if (e.key === 'Tab') {
      open = false;
    }
    e.stopPropagation();
  }
</script>

<div class="relative inline-block">
  <button
    bind:this={btn}
    type="button"
    class="flex size-7 items-center justify-center rounded-md text-muted hover:bg-surface-3 hover:text-fg"
    aria-label={label}
    aria-haspopup="menu"
    aria-expanded={open}
    onclick={(e) => {
      e.stopPropagation();
      open = !open;
    }}
  >
    <Icon name="more" size={18} />
  </button>
  {#if open}
    <div
      bind:this={menu}
      role="menu"
      tabindex="-1"
      aria-label={label}
      class="absolute top-8 right-0 z-20 min-w-40 rounded-md border border-line bg-surface-3 p-1 shadow-2"
      onkeydown={key}
    >
      {#each items as it (it.label)}
        <button
          type="button"
          role="menuitem"
          class="flex h-8 w-full items-center rounded-sm px-2.5 text-left text-sm hover:bg-surface-2 focus-visible:bg-surface-2 {it.danger ? 'text-bad' : 'text-fg'}"
          onclick={(e) => {
            e.stopPropagation();
            open = false;
            it.run();
          }}>{it.label}</button
        >
      {/each}
    </div>
  {/if}
</div>
