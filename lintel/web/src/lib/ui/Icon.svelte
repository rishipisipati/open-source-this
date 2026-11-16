<script lang="ts">
  export type IconName =
    | 'check' | 'mfa' | 'deny' | 'x' | 'search' | 'chevron-down' | 'chevron-right' | 'grip' | 'more' | 'plus'
    | 'copy' | 'alert' | 'info' | 'overview' | 'people' | 'groups' | 'apps' | 'policies' | 'sun' | 'moon'
    | 'monitor' | 'logout' | 'history' | 'trash' | 'spinner' | 'arrow-right' | 'key' | 'refresh' | 'success';
  let { name, size = 16, class: cls = '', label }: { name: IconName; size?: number; class?: string; label?: string } = $props();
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
  class="shrink-0 {cls} {name === 'spinner' ? 'animate-spin' : ''}"
  role={label ? 'img' : undefined}
  aria-label={label}
  aria-hidden={label ? undefined : 'true'}
>
  {#if name === 'check' || name === 'success'}<path d="M3.5 8.5l3 3 6-7" />
  {:else if name === 'mfa'}<path d="M8 1.5l6 6.5-6 6.5-6-6.5z" fill="currentColor" stroke="none" />
  {:else if name === 'deny'}<circle cx="8" cy="8" r="6" /><path d="M4 12L12 4" />
  {:else if name === 'x'}<path d="M4 4l8 8M12 4l-8 8" />
  {:else if name === 'search'}<circle cx="7" cy="7" r="4.5" /><path d="M10.5 10.5L14 14" />
  {:else if name === 'chevron-down'}<path d="M4 6l4 4 4-4" />
  {:else if name === 'chevron-right'}<path d="M6 4l4 4-4 4" />
  {:else if name === 'grip'}<g fill="currentColor" stroke="none"><circle cx="5.5" cy="3.5" r="1.2" /><circle cx="10.5" cy="3.5" r="1.2" /><circle cx="5.5" cy="8" r="1.2" /><circle cx="10.5" cy="8" r="1.2" /><circle cx="5.5" cy="12.5" r="1.2" /><circle cx="10.5" cy="12.5" r="1.2" /></g>
  {:else if name === 'more'}<g fill="currentColor" stroke="none"><circle cx="3.5" cy="8" r="1.3" /><circle cx="8" cy="8" r="1.3" /><circle cx="12.5" cy="8" r="1.3" /></g>
  {:else if name === 'plus'}<path d="M8 3v10M3 8h10" />
  {:else if name === 'copy'}<rect x="5.5" y="5.5" width="8" height="8" rx="1.5" /><path d="M10.5 5.5v-2a1 1 0 00-1-1h-6a1 1 0 00-1 1v6a1 1 0 001 1h2" />
  {:else if name === 'alert'}<path d="M8 2l6.5 11.5h-13z" /><path d="M8 6.5v3M8 11.5v.01" />
  {:else if name === 'info'}<circle cx="8" cy="8" r="6.25" /><path d="M8 7.5v3.5M8 5v.01" />
  {:else if name === 'overview'}<rect x="2" y="2" width="5" height="5" rx="1" /><rect x="9" y="2" width="5" height="5" rx="1" /><rect x="2" y="9" width="5" height="5" rx="1" /><rect x="9" y="9" width="5" height="5" rx="1" />
  {:else if name === 'people'}<circle cx="8" cy="5.5" r="2.75" /><path d="M2.5 14c.8-2.7 3-4 5.5-4s4.7 1.3 5.5 4" />
  {:else if name === 'groups'}<circle cx="5.5" cy="6" r="2.25" /><circle cx="11" cy="6.5" r="1.75" /><path d="M1.5 13.5c.6-2.2 2.2-3.3 4-3.3s3.4 1.1 4 3.3M10 10.3c1.9-.3 3.6.7 4.3 3" />
  {:else if name === 'apps'}<rect x="2" y="3" width="12" height="10" rx="1.5" /><path d="M2 6h12" />
  {:else if name === 'policies'}<path d="M8 1.75l5.25 2v4c0 3.2-2.3 5.4-5.25 6.5-2.95-1.1-5.25-3.3-5.25-6.5v-4z" />
  {:else if name === 'sun'}<circle cx="8" cy="8" r="2.75" /><path d="M8 1.5v1.5M8 13v1.5M1.5 8H3M13 8h1.5M3.4 3.4l1 1M11.6 11.6l1 1M3.4 12.6l1-1M11.6 4.4l1-1" />
  {:else if name === 'moon'}<path d="M13.5 9.5A5.5 5.5 0 116.5 2.5a4.5 4.5 0 007 7z" />
  {:else if name === 'monitor'}<rect x="1.75" y="2.5" width="12.5" height="8.5" rx="1" /><path d="M5.5 14h5M8 11v3" />
  {:else if name === 'logout'}<path d="M6 2.5H3.5a1 1 0 00-1 1v9a1 1 0 001 1H6M10.5 11l3-3-3-3M13.5 8H6" />
  {:else if name === 'history'}<path d="M2.5 8a5.5 5.5 0 101.6-3.9L2.5 5.7" /><path d="M2.5 2.5v3.2h3.2M8 5v3l2 1.5" />
  {:else if name === 'trash'}<path d="M2.5 4h11M6 4V2.5h4V4M4 4l.7 9.5h6.6L12 4" />
  {:else if name === 'spinner'}<path d="M8 2a6 6 0 106 6" />
  {:else if name === 'arrow-right'}<path d="M3 8h10M9 4l4 4-4 4" />
  {:else if name === 'key'}<circle cx="5" cy="10.5" r="2.75" /><path d="M7 8.5l6-6M11 4.5l1.5 1.5" />
  {:else if name === 'refresh'}<path d="M13.5 8a5.5 5.5 0 11-1.6-3.9M13.5 2.5v3h-3" />
  {/if}
</svg>
