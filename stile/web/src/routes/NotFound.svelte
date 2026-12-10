<script lang="ts">
  import { router } from '../lib/router.svelte';
  import { homeFor } from './index';
  import { session } from '../lib/stores/session.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import Button from '../lib/components/Button.svelte';
</script>

<div class="px-6 py-6">
  <h1 class="text-xl font-semibold">Page not found</h1>
  <EmptyState message="Check the address, or go back to your home screen.">
    {#snippet action()}<Button variant="primary" onclick={() => router.go(homeFor(session.user?.role))}>Go home</Button>{/snippet}
  </EmptyState>
</div>
