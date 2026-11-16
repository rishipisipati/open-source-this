<script lang="ts">
  let { text, idx }: { text: string; idx: number[] | null } = $props();
  const set = $derived(new Set(idx ?? []));
</script>

{#each text.split('') as ch, i (i)}{#if set.has(i)}<mark>{ch}</mark>{:else}{ch}{/if}{/each}

<style>
  mark { background: none; color: var(--accent); font-weight: 600; }
</style>
