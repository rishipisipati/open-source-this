<script lang="ts">
  import type { Snippet } from 'svelte';
  import Modal from './Modal.svelte';
  import Button from './Button.svelte';

  let {
    open,
    title,
    message,
    children,
    confirmLabel = 'Confirm',
    cancelLabel = 'Cancel',
    danger = false,
    busy = false,
    onconfirm,
    oncancel,
  }: {
    open: boolean;
    title: string;
    message?: string;
    children?: Snippet;
    confirmLabel?: string;
    cancelLabel?: string;
    danger?: boolean;
    busy?: boolean;
    onconfirm: () => void;
    oncancel: () => void;
  } = $props();
</script>

<Modal {open} {title} onclose={oncancel}>
  {#if message}<p>{message}</p>{/if}
  {@render children?.()}
  {#snippet footer()}
    <Button variant="ghost" onclick={oncancel} disabled={busy}>{cancelLabel}</Button>
    <Button variant={danger ? 'danger' : 'primary'} loading={busy} onclick={onconfirm}>{confirmLabel}</Button>
  {/snippet}
</Modal>
