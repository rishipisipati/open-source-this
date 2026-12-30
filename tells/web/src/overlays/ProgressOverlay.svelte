<script lang="ts">
  import Modal from '../components/Modal.svelte';
  import { engine } from '../lib/engine.svelte';
  import { num } from '../lib/format';
  const p = $derived(engine.progress);
  const pct = $derived(p && p.bytesTotal > 0 ? Math.round((100 * p.bytesDone) / p.bytesTotal) : null);
  const line = $derived.by(() => {
    if (!p) return 'Starting';
    if (p.phase === 'analysing') return 'Working it out';
    if (p.filesTotal === 0) return 'Starting';
    return `File ${num(Math.min(p.filesDone + 1, p.filesTotal))} of ${num(p.filesTotal)}`;
  });
  // Announce file changes only, not every byte.
  const announce = $derived(line);
</script>

<Modal title={engine.removing ? `Removing ${engine.removing}` : 'Reading your files'} onclose={() => engine.cancel()}>
  {#if engine.removing}<p class="mb-3 text-sm">Reading the rest again.</p>{/if}
  <p class="text-sm" aria-live="polite">{announce}</p>
  <label class="mt-3 block text-sm">
    <span class="sr-only">Progress</span>
    {#if pct === null}
      <progress class="bar"></progress>
    {:else}
      <progress class="bar" max="100" value={pct}>{pct}%</progress>
    {/if}
  </label>
  {#snippet actions()}
    <button type="button" class="btn btn-secondary" onclick={() => engine.cancel()}>Cancel</button>
  {/snippet}
</Modal>

<style>
  .bar { width: 100%; height: 8px; accent-color: var(--color-mark); }
</style>
