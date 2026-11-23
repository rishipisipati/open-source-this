<script lang="ts">
  let { parts }: { parts: { text: string; match: boolean }[] } = $props();
</script>

<span>{#each parts as p, i (i)}{#if p.match}<mark class="rounded-xs bg-accent-soft px-0.5 font-semibold text-accent-ink">{p.text}</mark>{:else}{p.text}{/if}{/each}</span>
