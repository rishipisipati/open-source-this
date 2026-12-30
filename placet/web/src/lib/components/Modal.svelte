<script lang="ts">
  import type { Snippet } from 'svelte';
  import { tick } from 'svelte';

  let {
    open,
    title,
    onclose,
    children,
    footer,
    width = 420,
  }: {
    open: boolean;
    title: string;
    onclose: () => void;
    children: Snippet;
    footer?: Snippet;
    width?: number;
  } = $props();

  let box: HTMLDivElement | null = $state(null);
  let heading: HTMLHeadingElement | null = $state(null);
  const uid = $props.id();

  $effect(() => {
    if (!open) return;
    const trigger = document.activeElement as HTMLElement | null;
    void tick().then(() => heading?.focus());
    return () => {
      if (trigger && document.contains(trigger)) trigger.focus();
    };
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onclose();
      return;
    }
    if (e.key !== 'Tab' || !box) return;
    const f = Array.from(
      box.querySelectorAll<HTMLElement>('button:not([disabled]), [href], input:not([disabled]), select, textarea, [tabindex]:not([tabindex="-1"])'),
    );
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
  <div class="u-scrim" aria-hidden="true" onclick={onclose}></div>
  <div
    bind:this={box}
    role="dialog"
    aria-modal="true"
    aria-labelledby="mh-{uid}"
    tabindex="-1"
    class="u-modal"
    style="--w: {width}px"
    {onkeydown}
  >
    <h2 id="mh-{uid}" bind:this={heading} tabindex="-1" class="text-[15px] font-semibold outline-none">{title}</h2>
    <div class="mt-2 text-sm text-ink-2">{@render children()}</div>
    {#if footer}<div class="mt-5 flex justify-end gap-2">{@render footer()}</div>{/if}
  </div>
{/if}
