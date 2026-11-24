<script lang="ts">
  import { tick } from 'svelte';
  import { micros4, parsePrice } from '../format';
  import Spinner from './Spinner.svelte';

  let {
    micros,
    label,
    onsave,
  }: { micros: number; label: string; onsave: (m: number) => Promise<string | null> } = $props();

  let editing = $state(false);
  let saving = $state(false);
  let draft = $state('');
  let error = $state<string | null>(null);
  let input: HTMLInputElement | null = $state(null);
  let button: HTMLButtonElement | null = $state(null);
  const uid = $props.id();

  async function start() {
    draft = micros4(micros);
    error = null;
    editing = true;
    await tick();
    input?.select();
  }
  async function stop(refocus = true) {
    editing = false;
    error = null;
    if (refocus) {
      await tick();
      button?.focus();
    }
  }
  async function commit() {
    const m = parsePrice(draft);
    if (m == null || m < 100000 || m > 20000000) {
      error = 'Enter a price like 2.3417';
      return;
    }
    if (m === micros) return stop();
    saving = true;
    const err = await onsave(m);
    saving = false;
    if (err) error = err;
    else await stop();
  }
</script>

{#if editing}
  <div class="relative inline-flex flex-col items-end">
    <div class="relative">
      <input
        bind:this={input}
        bind:value={draft}
        class="u-input num h-7 w-28 pr-10 text-right {error ? 'u-invalid' : ''}"
        aria-label={label}
        aria-invalid={error ? 'true' : undefined}
        aria-describedby={error ? `ip-${uid}` : undefined}
        inputmode="decimal"
        disabled={saving}
        onkeydown={(e) => {
          if (e.key === 'Enter') { e.preventDefault(); void commit(); }
          else if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); void stop(); }
        }}
        onblur={() => { if (!saving && !error) void stop(false); }}
      />
      <span class="pointer-events-none absolute inset-y-0 right-2 flex items-center text-2xs text-ink-3">
        {#if saving}<Spinner size={12} label="Saving" />{:else}$/gal{/if}
      </span>
    </div>
    {#if error}<p id="ip-{uid}" role="alert" class="mt-1 text-2xs text-danger-ink">{error}</p>{/if}
  </div>
{:else}
  <button bind:this={button} type="button" class="u-inline num" aria-label="{label}: {micros4(micros)} dollars per gallon. Press Enter to edit." onclick={start}>
    {micros4(micros)}
  </button>
{/if}

<style>
  .u-inline { font: inherit; color: var(--u-ink); border-bottom: 1px dashed transparent; padding: 1px 2px; border-radius: 2px; }
  .u-inline:hover { border-bottom-color: var(--u-ink-3); }
</style>
