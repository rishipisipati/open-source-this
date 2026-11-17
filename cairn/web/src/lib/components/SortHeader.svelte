<script lang="ts">
  let {
    label,
    key,
    sort,
    onsort,
    align = 'left',
  }: { label: string; key: string; sort: { key: string; dir: 'asc' | 'desc' }; onsort: (key: string) => void; align?: 'left' | 'right' } = $props();
  const active = $derived(sort.key === key);
</script>

<th scope="col" aria-sort={active ? (sort.dir === 'asc' ? 'ascending' : 'descending') : 'none'} class="px-3 font-semibold {align === 'right' ? 'text-right' : 'text-left'}">
  <button type="button" class="inline-flex items-center gap-1 rounded-xs py-1 hover:text-text {active ? 'text-text' : ''}" onclick={() => onsort(key)}>
    {label}
    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true" class={active ? 'opacity-100' : 'opacity-30'}>
      {#if !active || sort.dir === 'asc'}<path d="M5 2l3 4H2z" fill="currentColor" />{:else}<path d="M5 8l3-4H2z" fill="currentColor" />{/if}
    </svg>
  </button>
</th>
