<script lang="ts">
  // The wipe receipt moment (spec section 4): headline, counts typed in, a 4 s hold, then it dissolves
  // and the receipt is dropped from state (ondone). Counts only; there is nothing else to show.
  import { onMount, tick } from 'svelte';
  import { link } from '../router.svelte';
  import { int, bytes, bytesSpoken, minSec, minSecSpoken } from '../format';
  import type { Ending } from './session.svelte';
  import type { ModelCache } from './protocol';

  let { ending, ondone }: { ending: Ending; ondone: () => void } = $props();

  const CACHE: Record<ModelCache, string> = {
    unloaded: 'yes',
    deferred: 'after the last call using it ends',
    kept: 'no (kept by setting)',
    not_supported: 'no (the engine did not answer)',
    sim: 'no model (sim)',
  };
  const CACHE_SPOKEN: Record<ModelCache, string> = {
    unloaded: 'model cache unloaded',
    deferred: 'model cache unloaded after the last call using it ends',
    kept: 'model cache kept by setting',
    not_supported: 'model cache not unloaded, the engine did not answer',
    sim: 'no model cache in sim mode',
  };

  const copy = $derived.by(() => {
    const n = ending.personaName;
    if (ending.variant === 'network') return { h: 'The line went quiet.', sub: 'The connection ended. The server wiped the call anyway.' };
    if (ending.variant === 'missing')
      return { h: 'Forgotten, we expect.', sub: 'The receipt did not arrive. The server wipes on disconnect either way; check The Vow.' };
    switch (ending.receipt?.reason) {
      case 'idle_timeout':
        return { h: 'Hung up for you.', sub: 'No one spoke for 5 minutes.' };
      case 'max_duration':
        return { h: 'Forgotten.', sub: `The call reached its one-hour limit. ${n} has let go of it.` };
      case 'server_shutdown':
        return { h: 'Forgotten.', sub: 'The server is shutting down. It wiped the call first.' };
      case 'engine_failure':
        return { h: 'Forgotten.', sub: 'An engine failed, so the call ended. It was wiped anyway.' };
      case 'session_ended':
        return { h: 'Forgotten.', sub: 'Your session ended, so the call did too.' };
      default:
        return { h: 'Forgotten.', sub: `${n} has let go of this call.` };
    }
  });

  const rows = $derived.by(() => {
    const r = ending.receipt;
    if (!r) return [];
    return [
      ['Call lasted', minSec(r.duration_ms)],
      ['Turns', int(r.turns)],
      ['Audio zeroed', bytes(r.audio_bytes_zeroed)],
      ['Context dropped', `${int(r.context_tokens_dropped)} tokens`],
      ['Model cache unloaded', CACHE[r.model_cache]],
    ] as const;
  });

  const spoken = $derived.by(() => {
    const r = ending.receipt;
    if (!r) return `${copy.h} ${copy.sub}`;
    return (
      `${copy.h} Call lasted ${minSecSpoken(r.duration_ms)}, ${r.turns} turn${r.turns === 1 ? '' : 's'}, ` +
      `${bytesSpoken(r.audio_bytes_zeroed)} of audio zeroed, ${r.context_tokens_dropped} context tokens dropped, ${CACHE_SPOKEN[r.model_cache]}.`
    );
  });

  // Timeline: 0.8 s headline, 1.6 s rows (100 ms apart), 2.4 s hold 4 s, dissolve 600 ms.
  const reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  let step = $state(0); // 0 vessel only, 1 headline, 2 rows typing, 3 hold, 4 dissolving
  let shownRows = $state(0);
  let paused = $state(false);
  let announce = $state('');
  let heading: HTMLHeadingElement | null = $state(null);
  let timers: ReturnType<typeof setTimeout>[] = [];
  let holdLeft = reduced ? 6000 : 4000;
  let holdStarted = 0;
  let holdTimer: ReturnType<typeof setTimeout> | undefined;

  function at(ms: number, fn: () => void) {
    timers.push(setTimeout(fn, ms));
  }
  function clearAll() {
    timers.forEach(clearTimeout);
    timers = [];
  }

  function startHold() {
    step = 3;
    shownRows = rows.length;
    if (!paused) runHold();
  }
  function runHold() {
    clearTimeout(holdTimer);
    holdStarted = performance.now();
    holdTimer = setTimeout(dissolve, holdLeft);
  }
  function pauseHold() {
    if (step !== 3 || paused) return;
    paused = true;
    clearTimeout(holdTimer);
    holdLeft = Math.max(800, holdLeft - (performance.now() - holdStarted));
  }
  function resumeHold() {
    if (!paused) return;
    paused = false;
    if (step === 3) runHold();
  }
  function dissolve() {
    step = 4;
    at(reduced ? 120 : 600, ondone);
  }

  /** Esc or any key: skip straight to the hold. */
  export function skip() {
    if (step >= 3) return;
    clearAll();
    startHold();
  }

  onMount(() => {
    if (reduced) {
      step = 1;
      shownRows = rows.length;
      startHold();
    } else {
      at(800, () => (step = 1));
      at(1600, () => {
        step = 2;
        for (let i = 1; i <= rows.length; i++) at((i - 1) * 100, () => (shownRows = Math.max(shownRows, i)));
      });
      at(2400, startHold);
    }
    // Read once, as a whole.
    at(50, () => (announce = spoken));
    void tick().then(() => heading?.focus());
    return () => {
      clearAll();
      clearTimeout(holdTimer);
    };
  });
</script>

<div
  class="absolution"
  class:dissolve={step === 4}
  class:reduced
  data-testid="absolution"
  role="group"
  aria-labelledby="absolution-h"
  onmouseenter={pauseHold}
  onmouseleave={resumeHold}
  onfocusin={pauseHold}
  onfocusout={(e) => {
    if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node)) resumeHold();
  }}
>
  <p class="sr-only" role="status">{announce}</p>
  <h2 id="absolution-h" bind:this={heading} tabindex="-1" class="font-display text-4xl text-ink outline-none" class:show={step >= 1}>{copy.h}</h2>
  <p class="sub text-base text-ink-2" class:show={step >= 1}>
    {copy.sub}
    {#if ending.variant === 'missing'}<a href="/vow" onclick={link} class="text-accent-ink underline underline-offset-2">Open The Vow</a>{/if}
  </p>
  {#if rows.length}
    <dl class="receipt num">
      {#each rows as [k, v], i (k)}
        <div class="row" class:show={i < shownRows}>
          <dt>{k}</dt>
          <dd>{v}</dd>
        </div>
      {/each}
    </dl>
    <p class="foot text-xs text-ink-3" class:show={shownRows >= rows.length}>Counts only. The server kept no words, no audio, no log.</p>
  {/if}
</div>

<style>
  .absolution {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    text-align: center;
    transition:
      opacity 600ms linear,
      filter 600ms linear;
  }
  .absolution.reduced {
    transition: opacity 120ms linear;
  }
  .dissolve {
    opacity: 0;
    filter: blur(4px);
  }
  .reduced.dissolve {
    filter: none;
  }
  h2,
  .sub,
  .row,
  .foot {
    opacity: 0;
    transition: opacity var(--dur-base) linear;
  }
  .show {
    opacity: 1;
  }
  .receipt {
    margin-top: 14px;
    display: grid;
    gap: 6px;
    min-width: min(360px, 100%);
    font-size: 13px;
  }
  .row {
    display: flex;
    justify-content: space-between;
    gap: 24px;
    border-bottom: 1px dashed var(--u-line);
    padding-bottom: 6px;
  }
  .row dt {
    color: var(--u-ink-2);
    font-family: var(--font-sans);
  }
  .row dd {
    margin: 0;
    color: var(--u-ink);
  }
  .foot {
    margin-top: 8px;
  }
</style>
