<script lang="ts">
  import ScreenHead from '../components/ScreenHead.svelte';
  import Sentence from '../components/Sentence.svelte';
  import type { ViewModel } from '../lib/protocol';
  import { ui } from '../lib/ui.svelte';
  let { view }: { view: ViewModel } = $props();
  // Scores live only in this component's memory and are never saved.
  const qs = $derived(view.game);
  let i = $state(0);
  let pick = $state<string | null>(null);
  let revealed = $state(false);
  let score = $state(0);
  let error = $state(false);
  const q = $derived(qs[i] ?? null);
  const done = $derived(i >= qs.length);
  const SCREEN_LABEL: Record<string, string> = {
    rhythm: 'Rhythm', people: 'People', where: 'Where you talk', meta: 'According to Meta', voice: 'Your voice',
    watching: 'Watching', coverage: "What's in here", tells: 'Your tells', game: 'Call it',
  };
  function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!q) return;
    if (revealed) return next();
    if (!pick) {
      error = true;
      return;
    }
    error = false;
    revealed = true;
    if (pick === q.answer) score++;
  }
  function next() {
    i++;
    pick = null;
    revealed = false;
  }
  function again() {
    i = 0;
    score = 0;
    pick = null;
    revealed = false;
  }
  let group = $state<HTMLFieldSetElement>();
  function keys(e: KeyboardEvent) {
    const n = Number(e.key);
    if (!q || revealed || !(n >= 1 && n <= q.options.length)) return;
    e.preventDefault();
    pick = q.options[n - 1]!.id;
    group?.querySelectorAll<HTMLInputElement>('input')[n - 1]?.focus();
  }
</script>

<ScreenHead title="Call it">
  <p class="mt-2 text-sm text-muted">Nothing is saved.</p>
</ScreenHead>

{#if qs.length === 0}
  <p class="serif text-xl">Not enough data for a round. Add a Facebook, Instagram or WhatsApp export.</p>
{:else if done}
  <p class="serif text-2xl" aria-live="polite">{score} of {qs.length} called.</p>
  <button type="button" class="btn btn-primary mt-6" onclick={again}>Play again</button>
{:else if q}
  <form onsubmit={submit} class="max-w-[40rem]">
    <p class="text-xs text-muted tnum">Question {i + 1} of {qs.length}</p>
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <fieldset bind:this={group} class="mt-2" onkeydown={keys} disabled={revealed}>
      <legend class="serif text-2xl">{q.prompt}</legend>
      <div class="mt-5 grid gap-2">
        {#each q.options as o, k (o.id)}
          <label class={['opt', (revealed && o.id === q.answer) && 'right', (revealed && o.id === pick && o.id !== q.answer) && 'wrong']}>
            <input type="radio" autocomplete="off" name="call" value={o.id} bind:group={pick} />
            <span class="tnum text-xs text-muted">{k + 1}</span>
            <bdi>{o.label}</bdi>
            {#if revealed && o.id === q.answer}<span class="ml-auto text-sm font-semibold">Answer</span>{/if}
          </label>
        {/each}
      </div>
    </fieldset>
    {#if error}<p class="mt-2 text-sm text-danger">Pick one first.</p>{/if}
    <div aria-live="polite">
      {#if revealed}
        <p class="serif mt-6 text-xl">
          {pick === q.answer ? 'You called it.' : 'Not this time.'} <Sentence segs={q.reveal} />
        </p>
        <button type="button" class="link mt-2 text-sm" onclick={() => ui.go(q.screen)}>See it in {SCREEN_LABEL[q.screen]}</button>
      {/if}
    </div>
    <div class="mt-6">
      {#if revealed}
        <button type="submit" class="btn btn-primary">{i + 1 < qs.length ? 'Next question' : 'See your score'}</button>
      {:else}
        <button type="submit" class="btn btn-primary">Call it</button>
      {/if}
    </div>
    <p class="mt-4 text-xs text-muted">Keys 1 to {q.options.length} pick an answer, Enter calls it.</p>
  </form>
{/if}

<style>
  .opt {
    display: flex; align-items: center; gap: 0.75rem; min-height: 2.75rem; padding: 0.25rem 0.75rem;
    border: 1px solid var(--color-rule); border-radius: var(--radius-md); background: var(--color-sheet); cursor: pointer;
  }
  .opt:has(input:checked) { border-color: var(--color-ink); }
  .opt input { accent-color: var(--color-ink); }
  .right { border-color: var(--color-mark); }
  .wrong { border-color: var(--color-danger); }
  fieldset:disabled .opt { cursor: default; }
</style>
