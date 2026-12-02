<script lang="ts">
  /** One or more keys shown as chips, e.g. keys={['g','o']} or keys="?" */
  let { keys, label }: { keys: string | string[]; label?: string } = $props();
  const list = $derived(Array.isArray(keys) ? keys : [keys]);
</script>

<span class="inline-flex items-center gap-0.5 align-middle" aria-label={label} aria-hidden={label ? undefined : 'true'}>
  {#each list as k, i (i)}<kbd>{k}</kbd>{/each}
</span>
