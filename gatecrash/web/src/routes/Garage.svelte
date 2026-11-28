<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap } from '../lib/api/client';
  import type { Bank, BankList } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { link, router } from '../lib/router.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import Button from '../lib/components/Button.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import PipPicker from '../lib/game/PipPicker.svelte';
  import AboutScoring from '../lib/game/AboutScoring.svelte';
  import { load, save, savedPips } from '../lib/game/lanes';
  import { int, relative } from '../lib/format';

  const res = new Resource<BankList>(() => unwrap(api.GET('/api/banks')));
  let selectedId = $state<number | null>(null);
  let pips = $state(savedPips());
  let cardRefs: HTMLButtonElement[] = $state([]);

  const banks = $derived(res.data?.items ?? []);
  const selected = $derived(banks.find((b) => b.id === selectedId) ?? null);
  const lastRide = $derived(res.data?.last_ride ?? null);

  onMount(() => {
    void res.load().then(() => {
      const remembered = Number(load('gatecrash.bank'));
      const pick = banks.find((b) => b.id === remembered) ?? banks.find((b) => b.id === lastRide?.bank_id) ?? banks[0];
      if (pick) selectedId = pick.id;
    });
  });

  function choose(b: Bank, focus = false) {
    selectedId = b.id;
    save('gatecrash.bank', String(b.id));
    if (focus) cardRefs[banks.indexOf(b)]?.focus();
  }
  function setPips(n: number) {
    pips = n;
    save('gatecrash.pips', String(n));
  }
  function start() {
    if (selected) router.go(`/ride/${selected.id}?pips=${pips}`);
  }
  function cardKey(e: KeyboardEvent, i: number) {
    const n = banks.length;
    let j = -1;
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') j = (i + 1) % n;
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') j = (i - 1 + n) % n;
    if (j < 0) return;
    e.preventDefault();
    const b = banks[j];
    if (b) choose(b, true);
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || isTyping(e)) return;
    if (document.querySelector('[aria-modal="true"]')) return;
    const t = e.target as HTMLElement;
    if (t.closest('[role="radiogroup"]') && /^[0-9]$/.test(e.key)) return;
    if (/^[1-9]$/.test(e.key)) {
      const b = banks[Number(e.key) - 1];
      if (b) {
        e.preventDefault();
        choose(b, true);
      }
    } else if (e.key === '[') setPips(Math.max(1, pips - 1));
    else if (e.key === ']') setPips(Math.min(10, pips + 1));
    else if (e.key === 'Enter' && (t === document.body || t.closest('[data-bank-card]'))) {
      e.preventDefault();
      start();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-6xl flex-col gap-5 px-6 py-6">
  <div>
    <h1 class="font-display text-2xl font-semibold">Garage</h1>
    <p class="mt-1 text-ink-2">Pick a question bank, choose your health, and hit the road.</p>
  </div>

  {#if res.loading && !res.data}
    <div class="grid gap-4 md:grid-cols-[2fr_1fr]" aria-busy="true">
      <div class="grid gap-3 sm:grid-cols-2">
        {#each [1, 2, 3] as k (k)}
          <div class="u-card flex flex-col gap-3 p-4"><Skeleton width="60%" height={14} /><Skeleton width="80%" /><Skeleton width="40%" /></div>
        {/each}
      </div>
      <div class="u-card h-64 p-4"><Skeleton width="50%" height={14} /></div>
    </div>
  {:else if res.error}
    <ErrorState message="Couldn't load your garage. Check your connection and try again." onretry={() => res.load()} />
  {:else if banks.length === 0}
    <div class="u-card">
      <EmptyState message="No question banks yet. Upload a CSV or JSON file to build your first track.">
        {#snippet action()}<a href="/banks" onclick={link} class="u-btn u-btn-primary h-8 px-3">Go to Banks</a>{/snippet}
      </EmptyState>
    </div>
  {:else}
    <div class="grid items-start gap-5 md:grid-cols-[2fr_1fr]">
      <section aria-labelledby="banks-h">
        <h2 id="banks-h" class="mb-2 text-sm font-semibold text-ink-2">Question banks <span class="font-normal">(press <Kbd>1</Kbd>-<Kbd>9</Kbd>)</span></h2>
        <div role="radiogroup" aria-labelledby="banks-h" class="grid gap-3 sm:grid-cols-2">
          {#each banks as b, i (b.id)}
            <button
              bind:this={cardRefs[i]}
              type="button"
              role="radio"
              data-bank-card
              aria-checked={b.id === selectedId}
              tabindex={b.id === selectedId || (selectedId == null && i === 0) ? 0 : -1}
              onclick={() => choose(b)}
              onkeydown={(e) => cardKey(e, i)}
              class="u-card relative flex flex-col gap-2 p-4 text-left transition-colors hover:border-line-strong focus-visible:outline-2 focus-visible:outline-focus {b.id === selectedId
                ? 'border-accent! shadow-[inset_0_0_0_1px_var(--u-accent)]'
                : ''}"
            >
              {#if b.id === selectedId}
                <span class="absolute top-3 right-3 grid size-6 place-items-center rounded-full bg-accent text-ink-inverse" aria-hidden="true">
                  <svg width="12" height="12" viewBox="0 0 12 12"><path d="m2.5 6.5 2.3 2.3L9.5 3.8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" /></svg>
                </span>
              {/if}
              <span class="pr-8 font-display text-lg font-semibold text-ink">{b.name}</span>
              <span class="flex flex-wrap gap-1">
                {#each b.topics.slice(0, 4) as t (t.topic)}<Badge>{t.topic}</Badge>{/each}
                {#if b.topics.length > 4}<Badge>+{b.topics.length - 4}</Badge>{/if}
              </span>
              <span class="flex items-center justify-between text-sm text-ink-2">
                <span>{int(b.item_count)} questions</span>
                <span class={b.rating != null ? 'font-semibold text-ink' : ''}>{b.rating != null ? `Your rating ${b.rating}` : 'Not rated yet'}</span>
              </span>
            </button>
          {/each}
        </div>
      </section>

      <aside class="u-card sticky top-20 flex flex-col gap-4 p-4" aria-labelledby="ready-h">
        <h2 id="ready-h" class="font-display text-lg font-semibold">Ready to ride</h2>
        <div>
          <div class="text-xs font-semibold tracking-wide text-ink-2 uppercase">Bank</div>
          <div id="selected-bank" class="mt-0.5 font-medium text-ink">{selected?.name ?? 'Pick a bank'}</div>
        </div>
        <PipPicker value={pips} onchange={setPips} />
        <Button variant="primary" class="h-10 text-base" aria-describedby="selected-bank" disabled={!selected} onclick={start}>Start ride <Kbd>Enter</Kbd></Button>
        <p class="text-xs text-ink-2">Best on a keyboard. <Kbd>[</Kbd> <Kbd>]</Kbd> change pips.</p>
        {#if lastRide}
          <div class="border-t border-line pt-3 text-sm">
            <div class="text-xs font-semibold tracking-wide text-ink-2 uppercase">Last ride</div>
            <div class="mt-1 font-medium">{lastRide.bank_name}</div>
            <div class="text-ink-2">Score {int(lastRide.score)} · {lastRide.gates} {lastRide.gates === 1 ? "gate" : "gates"} · Rating {lastRide.rating} (± {lastRide.rating_pm})</div>
            <div class="mt-1 flex items-center justify-between">
              <span class="text-xs text-ink-2">{relative(lastRide.ended_at ?? lastRide.started_at)}</span>
              <a href="/rides/{lastRide.id}" onclick={link} class="text-sm font-medium text-accent-ink underline-offset-2 hover:underline">See results</a>
            </div>
          </div>
        {/if}
        <AboutScoring />
      </aside>
    </div>
  {/if}
</div>
