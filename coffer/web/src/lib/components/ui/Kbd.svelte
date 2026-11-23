<script lang="ts">
  let { keys, class: klass = '' }: { keys: string; class?: string } = $props();
</script>

<kbd class="inline-flex h-5 min-w-5 items-center justify-center rounded-sm border border-current/40 px-1 font-mono text-2xs leading-none font-normal {klass}">{keys}</kbd>
