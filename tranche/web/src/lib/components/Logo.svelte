<script lang="ts">
  let { wordmark = true, size = 'md' }: { wordmark?: boolean; size?: 'md' | 'lg' } = $props();
</script>

<span class="inline-flex items-center gap-[9px]">
  <span class="grid gap-[2.5px]" aria-hidden="true">
    <i class="block h-1 w-5 rounded-[1px] bg-accent"></i>
    <i class="ml-[5px] block h-1 w-[15px] rounded-[1px] bg-accent opacity-75"></i>
    <i class="ml-[10px] block h-1 w-[10px] rounded-[1px] bg-accent opacity-50"></i>
  </span>
  {#if wordmark}
    <b
      class="font-display leading-none tracking-[-0.025em] {size === 'lg' ? 'text-2xl' : 'text-[19px]'}"
      style="font-weight:650;font-variation-settings:'opsz' 30">Tranche</b
    >
  {/if}
</span>
