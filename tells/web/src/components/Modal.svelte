<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    title,
    onclose,
    children,
    actions,
  }: { title: string; onclose: () => void; children: Snippet; actions?: Snippet } = $props();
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
  class="modal"
  oncancel={(e) => {
    e.preventDefault();
    onclose();
  }}
>
  <h2 id={id} class="serif mb-3 text-2xl">{title}</h2>
  {@render children()}
  {#if actions}
    <div class="mt-6 flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">{@render actions()}</div>
  {/if}
</dialog>

<style>
  .modal {
    width: min(480px, calc(100vw - 2rem)); max-height: calc(100dvh - 2rem);
    margin: auto; padding: 1.5rem;
    background: var(--color-sheet); border: 1px solid var(--color-rule);
    border-radius: var(--radius-lg); box-shadow: var(--shadow-overlay);
  }
</style>
