<script lang="ts">
  import type { Snippet } from 'svelte';
  let { title, onclose, children }: { title: string; onclose: () => void; children: Snippet } = $props();
  let dlg: HTMLDialogElement;
  const id = $props.id();
  $effect(() => {
    const opener = document.activeElement as HTMLElement | null;
    dlg.showModal();
    return () => {
      if (dlg.open) dlg.close();
      opener?.focus?.();
    };
  });
</script>

<dialog
  bind:this={dlg}
  aria-labelledby={id}
  class="drawer"
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
>
  <div class="flex items-start justify-between gap-4">
    <h2 id={id} class="serif text-2xl"><bdi>{title}</bdi></h2>
    <button type="button" class="btn btn-secondary" onclick={onclose}>Close</button>
  </div>
  {@render children()}
</dialog>

<style>
  .drawer {
    margin: 0 0 0 auto; height: 100dvh; max-height: 100dvh; width: 480px; max-width: 100vw;
    padding: 1.5rem; overflow-y: auto;
    background: var(--color-sheet); border: 0; border-left: 1px solid var(--color-rule);
    box-shadow: var(--shadow-overlay);
  }
  @media (max-width: 39.99rem) { .drawer { width: 100vw; border-left: 0; } }
</style>
