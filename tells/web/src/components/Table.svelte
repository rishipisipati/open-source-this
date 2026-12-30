<script lang="ts">
  let {
    caption,
    head,
    rows,
    numeric = [],
    captionHidden = true,
  }: {
    caption: string;
    head: string[];
    rows: (string | number)[][];
    numeric?: number[];
    captionHidden?: boolean;
  } = $props();
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="scroll-region" tabindex="0" role="region" aria-label={caption}>
  <table class="data-table">
    <caption class={captionHidden ? 'sr-only' : 'mb-2 font-medium'}>{caption}</caption>
    <thead>
      <tr>
        {#each head as h, i (i)}<th class={[(numeric.includes(i)) && 'num']} scope="col">{h}</th>{/each}
      </tr>
    </thead>
    <tbody>
      {#each rows as r, ri (ri)}
        <tr>
          {#each r as c, i (i)}
            {#if i === 0}<th scope="row" class="font-normal">{c}</th>{:else}<td class={[(numeric.includes(i)) && 'num']}>{c}</td>{/if}
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</div>
