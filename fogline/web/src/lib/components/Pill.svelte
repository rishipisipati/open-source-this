<script lang="ts">
  import Icon from './Icon.svelte';
  let { result }: { result: string } = $props();
</script>

<!-- Opaque base under the tinted fill keeps text contrast on highlighted rows. -->
<span class="inline-flex rounded-full bg-surface">
  {#if result === 'win'}
    <span class="inline-flex h-6 items-center gap-1 rounded-full bg-good-bg px-2 text-xs font-medium text-good"><Icon name="check" size={12} />Win</span>
  {:else if result === 'loss'}
    <span class="inline-flex h-6 items-center gap-1 rounded-full bg-bad-bg px-2 text-xs font-medium text-bad"><Icon name="x" size={12} />Loss</span>
  {:else}
    <span class="inline-flex h-6 items-center rounded-full bg-surface-2 px-2 text-xs font-medium text-muted">No result</span>
  {/if}
</span>
