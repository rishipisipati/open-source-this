<script lang="ts">
  let { size = 14 }: { size?: number } = $props();
</script>

<span
  class="inline-block shrink-0 rounded-full border-[1.5px] border-current border-r-transparent opacity-80"
  style="width:{size}px;height:{size}px;animation:spin 700ms linear infinite"
  aria-hidden="true"
></span>
