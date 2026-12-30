<script lang="ts">
  let { rows = 8, cols = 6 }: { rows?: number; cols?: number } = $props();
</script>

{#each Array.from({ length: rows }, (_, i) => i) as r (r)}
  <tr aria-hidden="true">
    {#each Array.from({ length: cols }, (_, i) => i) as c (c)}
      <td><span class="u-skel" style="width: {40 + ((r * 7 + c * 13) % 45)}%"></span></td>
    {/each}
  </tr>
{/each}
