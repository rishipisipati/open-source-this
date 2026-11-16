<script lang="ts">
  import Icon from './Icon.svelte';
  import Button from './Button.svelte';
  let { message, onretry, class: cls = '' }: { message: string; onretry?: () => void; class?: string } = $props();
</script>

<div class="flex items-center gap-3 rounded-md border border-danger/40 bg-danger-bg p-4 text-sm text-danger {cls}" role="alert">
  <Icon name="alert" />
  <p class="flex-1">{message}</p>
  {#if onretry}<Button size="sm" onclick={onretry}>Try again</Button>{/if}
</div>
