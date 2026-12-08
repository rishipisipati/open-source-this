<script lang="ts" module>
  /** Cosmetic only: a stable hue per hero id (spec allows computing this client-side). */
  export function hue(id: number): number {
    let h = (id | 0) ^ 0x9e3779b9;
    h = Math.imul(h ^ (h >>> 16), 0x85ebca6b);
    h = Math.imul(h ^ (h >>> 13), 0xc2b2ae35);
    h ^= h >>> 16;
    return (h >>> 0) % 360;
  }
  export function initials(name: string): string {
    const words = name.replace(/[^\p{L}\p{N}\s-]/gu, '').split(/[\s-]+/).filter(Boolean);
    if (words.length === 0) return '?';
    if (words.length === 1) return words[0].slice(0, 2).charAt(0).toUpperCase() + words[0].slice(1, 2).toLowerCase();
    return (words[0][0] + words[words.length - 1][0]).toUpperCase();
  }
</script>

<script lang="ts">
  interface Props {
    hero: { id: number; display_name: string };
    size?: 'sm' | 'md' | 'lg';
    name?: boolean;
    class?: string;
  }
  let { hero, size = 'md', name = true, class: cls = '' }: Props = $props();
  const px = { sm: 20, md: 28, lg: 48 };
  const font = { sm: 'text-[9px]', md: 'text-[11px]', lg: 'text-lg' };
  const radius = { sm: 'rounded-[6px]', md: 'rounded-[8px]', lg: 'rounded-[10px]' };
</script>

<span class="inline-flex min-w-0 items-center gap-2 {cls}">
  <span
    aria-hidden="true"
    class="monogram inline-flex shrink-0 items-center justify-center font-semibold {font[size]} {radius[size]}"
    style="--h: {hue(hero.id)}; width: {px[size]}px; height: {px[size]}px;">{initials(hero.display_name)}</span
  >
  {#if name}<span class="truncate">{hero.display_name}</span>{/if}
</span>
