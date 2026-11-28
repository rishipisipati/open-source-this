<script lang="ts">
  import Spinner from '../components/Spinner.svelte';
  import { SAMPLE_CSV_URL } from './upload';
  // Drop target + file picker. The whole box is a button (keyboard: Enter/Space opens the picker).
  let { onfile, busy = false, busyText = '' }: { onfile: (f: File) => void; busy?: boolean; busyText?: string } = $props();
  const uid = $props.id();
  let over = $state(false);
  let input: HTMLInputElement | null = $state(null);

  function drop(e: DragEvent) {
    e.preventDefault();
    over = false;
    const f = e.dataTransfer?.files?.[0];
    if (f && !busy) onfile(f);
  }
  function picked() {
    const f = input?.files?.[0];
    if (f) onfile(f);
    if (input) input.value = '';
  }
</script>

<div class="flex flex-col gap-2">
  <button
    type="button"
    class="zone flex h-40 w-full flex-col items-center justify-center gap-2 rounded-md text-center"
    class:over
    aria-describedby="{uid}-help"
    aria-busy={busy ? 'true' : undefined}
    onclick={() => !busy && input?.click()}
    ondragover={(e) => {
      e.preventDefault();
      over = true;
    }}
    ondragleave={() => (over = false)}
    ondrop={drop}
  >
    {#if busy}
      <span class="flex items-center gap-2 text-ink-2"><Spinner /> {busyText || 'Checking your file...'}</span>
    {:else}
      <svg width="28" height="28" viewBox="0 0 24 24" fill="none" aria-hidden="true" class="text-ink-2"><path d="M12 16V4m0 0-4 4m4-4 4 4M4 15v3a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" /></svg>
      <span class="font-medium text-ink">Drop a CSV or JSON file here</span>
      <span class="u-btn u-btn-secondary h-7 px-3">or choose a file</span>
    {/if}
  </button>
  <input bind:this={input} type="file" accept=".csv,.json,text/csv,application/json" class="sr-only" tabindex="-1" aria-label="Question bank file" onchange={picked} />
  <p id="{uid}-help" class="text-xs text-ink-2">
    CSV columns: stem, option_a to option_d, correct (A-D), topic, difficulty (-3 to 3 or easy/medium/hard), explanation. Up to 2,000 rows, 1 MB.
    <a href={SAMPLE_CSV_URL} download="gatecrash-sample.csv" class="font-medium text-accent-ink underline">Download sample CSV</a>
  </p>
</div>

<style>
  .zone { border: 2px dashed var(--u-line-strong); background: var(--u-surface); transition: background 120ms, border-color 120ms; }
  .zone:hover { background: var(--u-surface-2); }
  .zone.over { background: var(--u-accent-soft); border-color: var(--u-accent); }
  .zone:focus-visible { outline: 2px solid var(--u-focus); outline-offset: 2px; }
</style>
