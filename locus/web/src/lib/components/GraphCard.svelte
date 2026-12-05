<script lang="ts">
  import { apiUrl } from '../api/client';
  import { link } from '../router.svelte';
  import { canvasTheme } from '../graph/palette.svelte';
  import { relative } from '../format';
  import Badge from './Badge.svelte';
  import RowMenu, { type MenuItem } from './graph/RowMenu.svelte';

  // Library card: engine-rendered SVG thumbnail (an <img>, never inlined), title, time, badges.
  let {
    href,
    title,
    thumbnail,
    updatedAt,
    shared = false,
    sample = false,
    menu = [],
    onclick,
    onkeydown,
  }: {
    href: string;
    title: string;
    thumbnail: string;
    updatedAt?: string;
    shared?: boolean;
    sample?: boolean;
    menu?: MenuItem[];
    onclick?: (e: MouseEvent) => void;
    onkeydown?: (e: KeyboardEvent) => void;
  } = $props();

  const src = $derived(apiUrl(thumbnail) + (canvasTheme.dark ? `${thumbnail.includes('?') ? '&' : '?'}theme=dark` : ''));
  const when = $derived(updatedAt ? relative(updatedAt) : '');
</script>

<div class="card group relative flex flex-col overflow-hidden rounded-[10px] border border-line bg-surface" role="listitem">
  <a
    {href}
    onclick={onclick ?? link}
    {onkeydown}
    class="card-link flex flex-col outline-none"
    data-card
  >
    <span class="block aspect-[16/10] border-b border-line bg-canvas">
      <img {src} alt="" class="h-full w-full object-cover" loading="lazy" decoding="async" />
    </span>
    <span class="flex flex-col gap-1 px-3 pb-3 pt-2.5">
      <span class="truncate pr-7 text-sm font-semibold text-ink">{title}<span class="sr-only">,</span></span>
      <span class="flex items-center gap-1.5 text-xs text-ink-3">
        {#if updatedAt}<span>Updated {when}</span>{/if}
        {#if shared}<Badge tone="accent">Public</Badge>{/if}
        {#if sample}<Badge tone="warn">Sample</Badge>{/if}
      </span>
    </span>
  </a>
  {#if menu.length}
    <div class="absolute bottom-2.5 right-2 opacity-70 transition-opacity group-focus-within:opacity-100 group-hover:opacity-100">
      <RowMenu label="Options for {title}" items={menu} />
    </div>
  {/if}
</div>

<style>
  .card {
    transition: box-shadow 90ms var(--ease-out-quick), border-color 90ms;
  }
  .card:hover {
    box-shadow: var(--shadow-1);
    border-color: var(--u-line-strong);
  }
  .card:has(.card-link:focus-visible) {
    outline: 2px solid var(--u-focus);
    outline-offset: 2px;
  }
</style>
