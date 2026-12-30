<script lang="ts">
  let {
    label,
    active,
    dir = 'ascending',
    onsort,
    align = 'left',
  }: {
    label: string;
    active: boolean;
    dir?: 'ascending' | 'descending';
    onsort: () => void;
    align?: 'left' | 'right';
  } = $props();
</script>

<th scope="col" aria-sort={active ? dir : 'none'} class={align === 'right' ? 'text-right' : ''}>
  <button type="button" class="u-sort {align === 'right' ? 'flex-row-reverse' : ''}" onclick={onsort}>
    {label}
    <svg width="8" height="10" viewBox="0 0 8 10" aria-hidden="true" class={active ? 'text-ink' : 'text-ink-3 opacity-50'}>
      {#if !active || dir === 'ascending'}<path d="M4 1l3 3.5H1z" fill="currentColor" />{/if}
      {#if !active || dir === 'descending'}<path d="M4 9L1 5.5h6z" fill="currentColor" />{/if}
    </svg>
  </button>
</th>
