<script lang="ts">
  import Compass from '@lucide/svelte/icons/compass';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import Button from '../lib/components/Button.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { session } from '../lib/stores/session.svelte';
  import { cpath } from '../lib/router.svelte';

  let { what = 'page' }: { what?: string } = $props();
  page.set({ crumbs: [{ label: 'Not found' }], title: 'Not found' });
  const home = $derived(session.company ? cpath(session.company.id) : '/companies');
</script>

<div class="px-6 py-10">
  <h1 tabindex="-1" class="vh">Not found</h1>
  <div class="panel mx-auto max-w-xl">
    <EmptyState icon={Compass} title="We couldn’t find that {what}." body={what === 'company' ? 'It may have been deleted, or the link is from another workspace.' : 'Check the address, or head back to the overview.'}>
      {#snippet actions()}<Button variant="primary" href={home}>{session.company ? 'Go to Overview' : 'All companies'}</Button>{/snippet}
    </EmptyState>
  </div>
</div>
