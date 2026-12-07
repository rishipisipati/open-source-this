<script lang="ts">
  import { initials } from '../format';
  let { name, size = 20 }: { name: string | null; size?: number } = $props();
  const hue = $derived(name ? [...name].reduce((a, c) => a + c.charCodeAt(0), 0) % 360 : 0);
</script>

<span
  class="inline-grid shrink-0 place-items-center rounded-full text-[10px] font-semibold"
  style="width:{size}px;height:{size}px;background:{name
    ? `color-mix(in oklch, oklch(0.62 0.12 ${hue}) 30%, var(--h-surface))`
    : 'var(--h-surface-3)'};color:var(--h-text)"
  aria-hidden="true"
>
  {name ? initials(name) : '?'}
</span>
