<script lang="ts">
  let { size = 'md' }: { size?: 'md' | 'lg' } = $props();
</script>

<!-- Wordmark: lowercase display face; a 1px line drops from the final "l" ascender to a small bob. -->
<span class="relative inline-flex w-fit self-start items-baseline font-display font-semibold tracking-tight text-fg {size === 'lg' ? 'text-4xl' : 'text-xl'}" aria-label="plumbline" role="img">
  <span aria-hidden="true">plumbline</span>
  <span aria-hidden="true" class="absolute flex flex-col items-center" style="right: -0.16em; top: 0.2em;">
    <span class="w-px bg-fg" style="height: 1.05em"></span>
    <span class="rounded-full bg-accent" style="width: {size === 'lg' ? '9px' : '6px'}; height: {size === 'lg' ? '9px' : '6px'}"></span>
  </span>
</span>
