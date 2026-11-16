<script lang="ts">
  import type { Snippet } from 'svelte';
  type T = 'success' | 'warn' | 'danger' | 'info' | 'neutral' | 'changed' | 'accent';
  let { tone = 'neutral', children, class: cls = '', mono = false }: { tone?: T; children: Snippet; class?: string; mono?: boolean } = $props();
  const C: Record<T, string> = {
    success: 'bg-success-bg text-success border-success/30',
    warn: 'bg-warn-bg text-warn border-warn/30',
    danger: 'bg-danger-bg text-danger border-danger/30',
    info: 'bg-info-bg text-info border-info/30',
    neutral: 'bg-sunken text-muted border-border',
    changed: 'bg-changed-bg text-changed border-changed/30',
    accent: 'bg-accent-soft text-accent border-accent/30',
  };
</script>

<span class="inline-flex h-5 items-center whitespace-nowrap rounded-sm border px-1.5 text-2xs font-semibold {mono ? 'font-mono' : ''} {C[tone]} {cls}">{@render children()}</span>
