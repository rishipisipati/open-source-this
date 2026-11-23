<script lang="ts">
  import type { Snippet } from 'svelte';

  /** Shows `text` to the right of the trigger after 400 ms hover or on keyboard focus. */
  let { text, kbd = '', children }: { text: string; kbd?: string; children: Snippet } = $props();
  let show = $state(false);
  let timer: ReturnType<typeof setTimeout> | null = null;
  const on = () => {
    timer = setTimeout(() => (show = true), 400);
  };
  const off = () => {
    if (timer) clearTimeout(timer);
    show = false;
  };
</script>

<div class="relative" role="presentation" onmouseenter={on} onmouseleave={off} onfocusin={on} onfocusout={off}>
  {@render children()}
  {#if show}
    <div role="tooltip" class="fade-in pointer-events-none absolute top-1/2 left-full z-50 ml-2 flex -translate-y-1/2 items-center gap-2 rounded-md bg-ink px-2 py-1 text-xs whitespace-nowrap text-canvas shadow-pop">
      {text}{#if kbd}<span class="font-mono opacity-75">{kbd}</span>{/if}
    </div>
  {/if}
</div>
