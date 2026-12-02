<script lang="ts" module>
  export type Tone = 'neutral' | 'info' | 'accent' | 'success' | 'warn' | 'danger';
</script>

<script lang="ts">
  import type { Snippet } from 'svelte';
  let {
    tone = 'neutral',
    dot = true,
    filled = false,
    outline = false,
    children,
  }: { tone?: Tone; dot?: boolean; filled?: boolean; outline?: boolean; children: Snippet } = $props();

  const toneCls: Record<Tone, string> = {
    neutral: 'bg-surface-sunken text-fg-muted',
    info: 'bg-info-subtle text-info-fg',
    accent: 'bg-accent-subtle text-accent-fg',
    success: 'bg-success-subtle text-success-fg',
    warn: 'bg-warn-subtle text-warn-fg',
    danger: 'bg-danger-subtle text-danger-fg',
  };
  const dotCls: Record<Tone, string> = {
    neutral: 'bg-fg-subtle',
    info: 'bg-info',
    accent: 'bg-accent',
    success: 'bg-success',
    warn: 'bg-warn',
    danger: 'bg-danger',
  };
</script>

<span
  class="inline-flex h-5 shrink-0 items-center gap-1.5 rounded-pill px-2 text-[11.5px] leading-none font-semibold whitespace-nowrap {toneCls[tone]}
    {outline ? 'border border-current' : ''}"
>
  {#if dot}<span class="size-1.5 rounded-full {dotCls[tone]} {filled ? 'ring-2 ring-current/30' : ''}" aria-hidden="true"></span>{/if}
  {@render children()}
</span>
