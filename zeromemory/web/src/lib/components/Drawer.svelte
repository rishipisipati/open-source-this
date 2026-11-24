<script lang="ts">
  import type { Snippet } from 'svelte';
  import { tick } from 'svelte';

  let {
    open,
    title,
    subtitle,
    width = 480,
    onclose,
    children,
    footer,
    docked = false,
  }: {
    open: boolean;
    title: string;
    subtitle?: Snippet;
    width?: number;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    /** docked = sits in layout (Dispatch), otherwise fixed overlay on the right */
    docked?: boolean;
  } = $props();

  let heading: HTMLHeadingElement | null = $state(null);
  let box: HTMLDivElement | null = $state(null);
  let trigger: Element | null = null;
  const uid = $props.id();

  $effect(() => {
    if (open) {
      trigger = document.activeElement;
      void tick().then(() => heading?.focus());
      return () => {
        const t = trigger as HTMLElement | null;
        if (t && document.contains(t)) t.focus();
      };
    }
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onclose();
      return;
    }
    // Overlay drawers trap focus (docked ones sit in the layout and do not).
    if (e.key !== 'Tab' || docked || !box) return;
    const f = Array.from(
      box.querySelectorAll<HTMLElement>('button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea, [tabindex]:not([tabindex="-1"])'),
    ).filter((el) => el.offsetParent !== null);
    if (f.length === 0) return;
    const first = f[0] as HTMLElement;
    const last = f[f.length - 1] as HTMLElement;
    if (e.shiftKey && (document.activeElement === first || document.activeElement === heading)) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  }
</script>

{#if open}
  <div
    bind:this={box}
    role="dialog"
    aria-modal={docked ? 'false' : 'true'}
    aria-labelledby="dh-{uid}"
    tabindex="-1"
    class="u-drawer {docked ? 'u-drawer-docked' : 'u-drawer-fixed'}"
    style="--w: {width}px"
    {onkeydown}
  >
    <header class="flex items-start justify-between gap-3 border-b border-line px-4 py-3">
      <div class="min-w-0">
        <h2 id="dh-{uid}" bind:this={heading} tabindex="-1" class="truncate text-[15px] font-[650] outline-none">{title}</h2>
        {#if subtitle}<div class="mt-1">{@render subtitle()}</div>{/if}
      </div>
      <button type="button" class="u-btn u-btn-ghost h-8 w-8 px-0" aria-label="Close" onclick={onclose}>
        <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><path d="M3 3l8 8M11 3l-8 8" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" /></svg>
      </button>
    </header>
    <div class="min-h-0 flex-1 overflow-y-auto px-4 py-3">
      {@render children()}
    </div>
    {#if footer}
      <footer class="flex items-center justify-end gap-2 border-t border-line bg-surface px-4 py-3">{@render footer()}</footer>
    {/if}
  </div>
{/if}
