<script lang="ts">
  import Modal from '../components/Modal.svelte';
  import { engine } from '../lib/engine.svelte';
  import { ui } from '../lib/ui.svelte';
  let { current }: { current: string } = $props();
  const all: string[] = (() => {
    try {
      return Intl.supportedValuesOf('timeZone');
    } catch {
      return ['UTC'];
    }
  })();
  let q = $state('');
  let tz = $state('');
  $effect.pre(() => {
    if (!tz) tz = current;
  });
  const list = $derived(q ? all.filter((z) => z.toLowerCase().includes(q.toLowerCase().replaceAll(' ', '_'))) : all);
  const close = () => (ui.timezoneOpen = false);
  function use(e: SubmitEvent) {
    e.preventDefault();
    if (tz && tz !== current) engine.setTimezone(tz);
    close();
  }
</script>

<Modal title="Timezone" onclose={close}>
  <form id="tz-form" onsubmit={use}>
    <label class="block text-sm font-medium" for="tz-search">Search timezones</label>
    <input id="tz-search" class="field mt-1" type="search" autocomplete="off" bind:value={q} />
    <label class="mt-4 block text-sm font-medium" for="tz-select">Timezone</label>
    <select id="tz-select" class="field mt-1" size="8" autocomplete="off" bind:value={tz}>
      {#each list as z (z)}<option value={z}>{z.replaceAll('_', ' ')}</option>{/each}
    </select>
    <p class="mt-3 text-xs text-muted">Travel shifts the hours. Times use one zone for the whole range.</p>
  </form>
  {#snippet actions()}
    <button type="button" class="btn btn-secondary" onclick={close}>Cancel</button>
    <button type="submit" form="tz-form" class="btn btn-primary">Use timezone</button>
  {/snippet}
</Modal>
