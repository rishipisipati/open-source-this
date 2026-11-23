<script lang="ts">
  import { untrack } from 'svelte';
  import Modal from '../../components/ui/Modal.svelte';
  import Button from '../../components/ui/Button.svelte';
  import Input from '../../components/ui/Input.svelte';

  let {
    title,
    initial = '',
    action,
    onclose,
    onsave,
  }: { title: string; initial?: string; action: string; onclose: () => void; onsave: (name: string) => Promise<string | null> } = $props();

  let name = $state(untrack(() => initial));
  let error = $state<string | null>(null);
  let busy = $state(false);
  let el: HTMLInputElement | null = $state(null);

  $effect(() => {
    if (el && initial) {
      const dot = initial.lastIndexOf('.');
      el.setSelectionRange(0, dot > 0 ? dot : initial.length);
    }
  });

  async function submit() {
    const n = name.trim();
    if (!n) return void (error = 'Enter a name.');
    if (/[/\\]/.test(n) || n === '.' || n === '..') return void (error = 'Names cannot contain / or \\, or be "." or "..".');
    busy = true;
    error = await onsave(n);
    busy = false;
  }
</script>

<Modal {title} {onclose} onsubmit={submit}>
  <Input label="Name" bind:value={name} bind:el {error} data-autofocus maxlength={255} />
  {#snippet footer()}
    <Button data-cancel onclick={onclose}>Cancel</Button>
    <Button type="submit" variant="primary" loading={busy}>{action}</Button>
  {/snippet}
</Modal>
