<script lang="ts">
  import PageHeader from '../lib/ui/PageHeader.svelte';
  import EmptyState from '../lib/ui/EmptyState.svelte';
</script>

<PageHeader title="Page not found" />
<EmptyState message="There's nothing at this address. Use the sidebar or press Ctrl K to jump somewhere.">
  <a href="/overview" class="text-sm font-semibold text-accent underline">Go to Overview</a>
</EmptyState>
