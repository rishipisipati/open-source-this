<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import Logo from './Logo.svelte';

  interface Props {
    title: string;
    body?: string;
    tone?: 'neutral' | 'error';
    mark?: boolean;
    actions?: Snippet;
    compact?: boolean;
  }
  let { title, body, tone = 'neutral', mark = false, actions, compact = false }: Props = $props();
</script>

<div
  class="flex flex-col items-center text-center {compact ? 'gap-2 py-8' : 'gap-3 rounded-lg border border-line bg-surface px-6 py-14'}"
  role={tone === 'error' ? 'alert' : undefined}
>
  {#if mark}
    <Logo size={32} wordmark={false} />
  {:else if tone === 'error'}
    <span class="text-bad"><Icon name="alert" size={22} /></span>
  {/if}
  <h2 class="text-lg font-semibold">{title}</h2>
  {#if body}<p class="max-w-[46ch] text-sm text-muted">{body}</p>{/if}
  {#if actions}<div class="mt-2 flex flex-wrap justify-center gap-2">{@render actions()}</div>{/if}
</div>
