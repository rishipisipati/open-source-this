<script lang="ts">
  import Button from './Button.svelte';
  import Modal from './Modal.svelte';
  interface Props {
    title: string;
    message: string;
    confirmLabel: string;
    danger?: boolean;
    busy?: boolean;
    onconfirm: () => void;
    oncancel: () => void;
  }
  let { title, message, confirmLabel, danger = false, busy = false, onconfirm, oncancel }: Props = $props();
</script>

<Modal {title} onclose={oncancel} role="alertdialog">
  <p>{message}</p>
  {#snippet footer()}
    <Button variant="ghost" onclick={oncancel}>Cancel</Button>
    <Button variant={danger ? 'danger-solid' : 'primary'} loading={busy} onclick={onconfirm} data-autofocus>{confirmLabel}</Button>
  {/snippet}
</Modal>
