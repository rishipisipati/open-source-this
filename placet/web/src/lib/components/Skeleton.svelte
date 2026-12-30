<script lang="ts">
  // Loading placeholder line. Put aria-busy="true" on the loading region (tests wait for it to clear).
  let { width = '100%', height = 10 }: { width?: string; height?: number } = $props();
</script>

<span class="u-skel" style="width: {width}; height: {height}px" aria-hidden="true"></span>
