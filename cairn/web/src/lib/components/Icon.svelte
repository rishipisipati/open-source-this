<script lang="ts">
  export type IconName =
    | 'class' | 'items' | 'settings' | 'sun' | 'moon' | 'monitor' | 'signout' | 'close' | 'check'
    | 'search' | 'play' | 'pause' | 'step' | 'reset' | 'chevron-left' | 'chevron-right' | 'plus' | 'keyboard' | 'flag';
  let { name, size = 16, class: cls = '' }: { name: IconName; size?: number; class?: string } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" class={cls} aria-hidden="true">
  {#if name === 'class'}<path d="M4 20v-1a5 5 0 0 1 5-5h0a5 5 0 0 1 5 5v1M9 11a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM16 11a3 3 0 1 0 0-6M20 20v-1a5 5 0 0 0-3-4.6" />
  {:else if name === 'items'}<path d="M4 5h16v4H4zM4 11h16v4H4zM4 17h10v3H4z" />
  {:else if name === 'settings'}<path d="M4 7h10M18 7h2M4 17h4M12 17h8M14 4v6M8 14v6" />
  {:else if name === 'sun'}<circle cx="12" cy="12" r="4" /><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
  {:else if name === 'moon'}<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z" />
  {:else if name === 'monitor'}<rect x="3" y="4" width="18" height="12" rx="2" /><path d="M8 20h8M12 16v4" />
  {:else if name === 'signout'}<path d="M15 4h3a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2h-3M10 17l-5-5 5-5M5 12h11" />
  {:else if name === 'close'}<path d="M6 6l12 12M18 6L6 18" />
  {:else if name === 'check'}<path d="M5 12.5l4.5 4.5L19 7.5" />
  {:else if name === 'search'}<circle cx="11" cy="11" r="6" /><path d="M20 20l-4.5-4.5" />
  {:else if name === 'play'}<path d="M7 5l12 7-12 7z" />
  {:else if name === 'pause'}<path d="M8 5v14M16 5v14" />
  {:else if name === 'step'}<path d="M6 5l9 7-9 7zM18 5v14" />
  {:else if name === 'reset'}<path d="M4 4v6h6M4.5 15a8 8 0 1 0 1.9-8.3L4 10" />
  {:else if name === 'chevron-left'}<path d="M15 6l-6 6 6 6" />
  {:else if name === 'chevron-right'}<path d="M9 6l6 6-6 6" />
  {:else if name === 'plus'}<path d="M12 5v14M5 12h14" />
  {:else if name === 'keyboard'}<rect x="2" y="6" width="20" height="12" rx="2" /><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M7 14h10" />
  {:else if name === 'flag'}<path d="M5 21V4M5 4h11l-2 4 2 4H5" />{/if}
</svg>
