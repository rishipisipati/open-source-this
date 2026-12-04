<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  interface Props {
    title: string;
    body: string;
    tone?: 'neutral' | 'error';
    action?: Snippet;
    compact?: boolean;
  }
  let { title, body, tone = 'neutral', action, compact = false }: Props = $props();
</script>

<div class="flex flex-col items-center justify-center text-center {compact ? 'gap-1.5 px-4 py-8' : 'gap-2 px-6 py-16'}" role={tone === 'error' ? 'alert' : undefined}>
  <!-- the plumb mark: a vertical hairline ending in a bob -->
  <span class="mb-1 flex flex-col items-center {tone === 'error' ? 'text-danger' : 'text-border-strong'}" aria-hidden="true">
    {#if tone === 'error'}<Icon name="alert" size={22} />{:else}<span class="h-7 w-px bg-current"></span><span class="size-2 rounded-full bg-current"></span>{/if}
  </span>
  <h3 class="text-base font-semibold text-fg">{title}</h3>
  <p class="max-w-sm text-sm text-fg-muted">{body}</p>
  {#if action}<div class="mt-2">{@render action()}</div>{/if}
</div>
