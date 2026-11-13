<script lang="ts">
  import type { Snippet } from 'svelte';
  import Info from '@lucide/svelte/icons/info';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  interface Props {
    tone?: 'info' | 'warn' | 'danger' | 'trace';
    role?: 'status' | 'alert' | 'note';
    children: Snippet;
    class?: string;
  }
  let { tone = 'info', role = 'status', children, class: klass = '' }: Props = $props();
</script>

<div class="banner banner-{tone} {klass}" {role}>
  {#if tone === 'info' || tone === 'trace'}
    <Info size={16} strokeWidth={1.6} class="mt-0.5 shrink-0 {tone === 'trace' ? 'text-trace' : 'text-accent'}" aria-hidden="true" />
  {:else}
    <TriangleAlert size={16} strokeWidth={1.6} class="mt-0.5 shrink-0 {tone === 'danger' ? 'text-danger' : 'text-warning'}" aria-hidden="true" />
  {/if}
  <div class="min-w-0 flex-1">{@render children()}</div>
</div>
