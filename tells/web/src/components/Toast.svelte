<script lang="ts">
  let { message, ondone }: { message: string | null; ondone: () => void } = $props();
  let paused = $state(false);
  $effect(() => {
    if (!message || paused) return;
    const t = setTimeout(ondone, 6000);
    return () => clearTimeout(t);
  });
</script>

<div role="status" class="toast-wrap" aria-live="polite">
  {#if message}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="toast"
      onmouseenter={() => (paused = true)}
      onmouseleave={() => (paused = false)}
      onfocusin={() => (paused = true)}
      onfocusout={() => (paused = false)}
    >
      {message}
    </div>
  {/if}
</div>

<style>
  .toast-wrap {
    position: fixed; left: 0; right: 0; bottom: 1.5rem; display: flex; justify-content: center;
    pointer-events: none; z-index: 40; padding: 0 1rem;
  }
  .toast {
    pointer-events: auto; max-width: 32rem; padding: 0.75rem 1rem;
    background: var(--color-ink); color: var(--color-paper);
    border-radius: var(--radius-md); font-size: var(--text-sm);
  }
</style>
