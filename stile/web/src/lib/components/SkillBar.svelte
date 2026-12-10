<script lang="ts">
  import { pct } from '../format';

  // One skill's mastery P(L). As a button it opens the explain trace; otherwise a read-only progressbar.
  // `delta` (percent points, set by the parent for ~3 s after a step) is printed as text, never color only.
  let {
    name,
    p,
    mastered,
    delta = null,
    threshold = 0.95,
    onclick,
  }: {
    name: string;
    p: number;
    mastered: boolean;
    delta?: number | null;
    threshold?: number;
    onclick?: () => void;
  } = $props();

  const value = $derived(pct(p));
  const deltaText = $derived(delta == null || delta === 0 ? '' : delta > 0 ? `+${delta}` : `−${Math.abs(delta)}`);
</script>

{#snippet body()}
  <span class="flex items-baseline justify-between gap-3">
    <span class="truncate text-sm text-ink">{name}</span>
    <span class="flex items-baseline gap-2">
      {#if deltaText}<span class="num text-sm {delta! > 0 ? 'text-ok-ink' : 'text-ink-2'}" data-changed>{deltaText}</span>{/if}
      <span class="num text-sm text-ink">{value}%</span>
    </span>
  </span>
  <span class="relative mt-1.5 block h-2 rounded-full bg-surface-3" aria-hidden="true">
    <span
      class="skill-fill absolute inset-y-0 left-0 rounded-full {mastered ? 'bg-ok' : 'bg-accent'}"
      style="width: {value}%"
    ></span>
    <span class="absolute -top-0.5 -bottom-0.5 w-0.5 bg-ink-3" style="left: calc({threshold * 100}% - 1px)"></span>
  </span>
{/snippet}

{#if onclick}
  <button type="button" class="block w-full rounded-md px-2 py-1.5 text-left hover:bg-surface-2" {onclick}>
    {@render body()}
    <span class="sr-only">{mastered ? ', mastered' : ''}. Show why</span>
  </button>
{:else}
  <div
    class="px-0 py-1.5"
    role="progressbar"
    aria-label={name}
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={value}
    aria-valuetext="{name} {value} percent{mastered ? ', mastered' : ''}"
  >
    {@render body()}
  </div>
{/if}

<style>
  .skill-fill {
    transition: width 400ms var(--ease-out-quick), background-color 150ms ease-out;
  }
</style>
