<script lang="ts">
  import { router } from '../lib/router.svelte';
  import { HOME } from './index';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import Button from '../lib/components/Button.svelte';
</script>

<div class="px-6 py-6">
  <h1 class="text-xl font-semibold">Page not found</h1>
  <EmptyState message="This page doesn't exist.">
    {#snippet action()}<Button variant="primary" onclick={() => router.go(HOME)}>Go home</Button>{/snippet}
  </EmptyState>
</div>
