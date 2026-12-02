<script lang="ts">
  type Name =
    | 'overview' | 'requests' | 'rules' | 'creators' | 'outreach' | 'grip' | 'x' | 'plus' | 'chevron'
    | 'check' | 'search' | 'arrow-up' | 'arrow-down' | 'history' | 'play' | 'pause' | 'logout' | 'alert';
  let { name, size = 16, label }: { name: Name; size?: number; label?: string } = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 16 16"
  fill="none"
  stroke="currentColor"
  stroke-width="1.5"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden={label ? undefined : 'true'}
  role={label ? 'img' : undefined}
  aria-label={label}
  class="shrink-0"
>
  {#if name === 'overview'}<path d="M2.5 13.5V9M6 13.5V4M9.5 13.5V7M13 13.5V2.5" />
  {:else if name === 'requests'}<path d="M2.5 3.5h11v7h-6l-3 2.5v-2.5h-2z" />
  {:else if name === 'rules'}<path d="M3 4h10M3 8h6M3 12h8" />
  {:else if name === 'creators'}<circle cx="8" cy="5.5" r="2.5" /><path d="M3 13.5c.6-2.6 2.6-4 5-4s4.4 1.4 5 4" />
  {:else if name === 'outreach'}<path d="M14 2 2 7l5 2 2 5z" /><path d="M7 9l3-3" />
  {:else if name === 'grip'}<g fill="currentColor" stroke="none"><circle cx="6" cy="4" r="1.1" /><circle cx="10" cy="4" r="1.1" /><circle cx="6" cy="8" r="1.1" /><circle cx="10" cy="8" r="1.1" /><circle cx="6" cy="12" r="1.1" /><circle cx="10" cy="12" r="1.1" /></g>
  {:else if name === 'x'}<path d="M4.5 4.5l7 7M11.5 4.5l-7 7" />
  {:else if name === 'plus'}<path d="M8 3.5v9M3.5 8h9" />
  {:else if name === 'chevron'}<path d="M4.5 6.5 8 10l3.5-3.5" />
  {:else if name === 'check'}<path d="M3.5 8.5 6.5 11.5 12.5 4.5" />
  {:else if name === 'search'}<circle cx="7" cy="7" r="4" /><path d="M10 10l3.5 3.5" />
  {:else if name === 'arrow-up'}<path d="M8 13V3M4 7l4-4 4 4" />
  {:else if name === 'arrow-down'}<path d="M8 3v10M4 9l4 4 4-4" />
  {:else if name === 'history'}<path d="M2.5 8a5.5 5.5 0 1 0 1.6-3.9M2.5 2.5v2.5H5" /><path d="M8 5v3l2 1.5" />
  {:else if name === 'play'}<path d="M5 3.5v9l7-4.5z" />
  {:else if name === 'pause'}<path d="M5.5 3.5v9M10.5 3.5v9" />
  {:else if name === 'logout'}<path d="M6 2.5H3v11h3M10 5l3 3-3 3M13 8H6" />
  {:else if name === 'alert'}<path d="M8 2.5 14 13H2z" /><path d="M8 6.5v3M8 11.2v.1" />
  {/if}
</svg>
