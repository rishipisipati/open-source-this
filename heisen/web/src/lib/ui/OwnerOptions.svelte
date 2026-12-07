<script lang="ts">
  import { api, unwrap } from '../api/client';
  import { session } from '../state/session.svelte';
  import { ui } from '../state/ui.svelte';

  $effect(() => {
    if (ui.facets) return;
    unwrap(api.GET('/api/v1/projects/{p}/tests/facets', { params: { path: { p: session.slug } } }))
      .then((f) => (ui.facets = f))
      .catch(() => {});
  });
  const owners = $derived((ui.facets?.owners ?? []).filter((o) => o.value !== 'unassigned'));
</script>

<datalist id="owner-options">
  {#each owners as o (o.value)}<option value={o.value}></option>{/each}
</datalist>
