<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap } from '../lib/api/client';
  import type { Bank, BankList, Course, CourseList, Garage, Mode, Trophies } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { link, router } from '../lib/router.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import Button from '../lib/components/Button.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Select from '../lib/components/Select.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import PipPicker from '../lib/game/PipPicker.svelte';
  import AboutScoring from '../lib/game/AboutScoring.svelte';
  import Medal from '../lib/game/Medal.svelte';
  import FluencyBar from '../lib/game/FluencyBar.svelte';
  import { load, save, savedPips } from '../lib/game/lanes';
  import { MEDAL_NAME, gapText, shortTime, tz } from '../lib/game/speedrun';
  import { int, relative } from '../lib/format';

  const res = new Resource<BankList>(() => unwrap(api.GET('/api/banks')));
  const garage = new Resource<Garage>(() => unwrap(api.GET('/api/garage', { params: { query: { tz: tz() ?? 'UTC' } } })));
  const trophies = new Resource<Trophies>(() => unwrap(api.GET('/api/trophies')));
  let courses = $state<CourseList | null>(null);
  let coursesError = $state(false);
  let selectedId = $state<number | null>(null);
  let pips = $state(savedPips());
  let mode = $state<Mode>(load('gatecrash.mode') === 'speedrun' ? 'speedrun' : 'classic');
  let seed = $state('1');
  let confirmNew = $state(false);
  let cardRefs: HTMLButtonElement[] = $state([]);
  /** A WebXR headset (e.g. Quest Browser) can run the VR ride. */
  let vr = $state(false);

  const banks = $derived(res.data?.items ?? []);
  const selected = $derived(banks.find((b) => b.id === selectedId) ?? null);
  const lastRide = $derived(res.data?.last_ride ?? null);
  const streak = $derived(garage.data?.streak ?? null);
  const nudge = $derived(garage.data?.nudge ?? null);
  const course = $derived<Course | null>(courses?.items.find((c) => String(c.seed) === seed) ?? courses?.items[0] ?? null);
  /** Default course record per bank (trophy room data) for the card's medal + PB. */
  const defaults = $derived(new Map((trophies.data?.banks ?? []).map((b) => [b.bank_id, b.courses.find((c) => c.is_default) ?? b.courses[0] ?? null])));

  onMount(() => {
    void garage.load();
    void trophies.load();
    void res.load().then(() => {
      const remembered = Number(load('gatecrash.bank'));
      const pick = banks.find((b) => b.id === remembered) ?? banks.find((b) => b.id === lastRide?.bank_id) ?? banks[0];
      if (pick) choose(pick);
    });
  });

  async function loadCourses(id: number) {
    coursesError = false;
    try {
      const c = await unwrap(api.GET('/api/banks/{bank_id}/courses', { params: { path: { bank_id: id } } }));
      if (selectedId !== id) return;
      courses = c;
      const s = load(`gatecrash.seed.${id}`);
      seed = c.items.some((x) => String(x.seed) === s) ? (s as string) : String(c.items[0]?.seed ?? 1);
    } catch {
      if (selectedId === id) coursesError = true;
    }
  }

  function choose(b: Bank, focus = false) {
    if (selectedId !== b.id) {
      selectedId = b.id;
      courses = null;
      void loadCourses(b.id);
    }
    save('gatecrash.bank', String(b.id));
    if (focus) cardRefs[banks.indexOf(b)]?.focus();
  }
  function setPips(n: number) {
    pips = n;
    save('gatecrash.pips', String(n));
  }
  function setMode(m: Mode) {
    mode = m;
    save('gatecrash.mode', m);
  }
  function setSeed(s: string) {
    seed = s;
    if (selectedId) save(`gatecrash.seed.${selectedId}`, s);
  }
  function start(newCourse = false, inVr = false) {
    if (!selected) return;
    const base = inVr ? '/vr' : '/ride';
    if (mode === 'classic') router.go(`${base}/${selected.id}?pips=${pips}`);
    else router.go(`${base}/${selected.id}?mode=speedrun&${newCourse ? 'new=1' : `seed=${course?.seed ?? 1}`}`);
  }
  onMount(() => {
    void navigator.xr?.isSessionSupported('immersive-vr').then((ok) => (vr = ok)).catch(() => {});
  });
  function newCourse() {
    if (course?.record) confirmNew = true;
    else start(true);
  }
  function courseLabel(c: Course, b: Bank | null) {
    const base = b && c.size >= b.item_count ? `Whole bank (${c.size} questions)` : `${c.size} questions`;
    return c.is_default ? base : `${base}, course #${c.seed}`;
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
    if (t.tagName === 'SELECT') return;
    const k = e.key;
    if (/^[1-9]$/.test(k)) {
      const b = banks[Number(k) - 1];
      if (b) {
        e.preventDefault();
        choose(b, true);
      }
    } else if (k === 'c' || k === 'C') setMode('classic');
    else if (k === 's' || k === 'S') setMode('speedrun');
    else if ((k === 'n' || k === 'N') && mode === 'speedrun') newCourse();
    else if (k === 't' || k === 'T') router.go('/trophies');
    else if ((k === 'v' || k === 'V') && vr) start(false, true);
    else if (k === '[' && mode === 'classic') setPips(Math.max(1, pips - 1));
    else if (k === ']' && mode === 'classic') setPips(Math.min(10, pips + 1));
    else if (k === 'Enter' && (t === document.body || t.closest('[data-bank-card]'))) {
      e.preventDefault();
      start();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-6xl flex-col gap-5 px-6 py-6">
  <div class="flex flex-wrap items-end justify-between gap-4">
    <div>
      <h1 class="font-display text-2xl font-semibold">Garage</h1>
      <p class="mt-1 text-ink-2">Pick a question bank and a mode, then hit the road.</p>
    </div>
    {#if streak}
      <div class="flex flex-col items-end gap-1" data-testid="streak">
        <div class="flex items-center gap-3">
          <svg width="28" height="32" viewBox="0 0 28 32" aria-hidden="true" class:dim={streak.current_days === 0}>
            <path d="M14 1c2 6 10 9 10 18a10 10 0 0 1-20 0c0-5 3-7 4-11 1 3 2 4 3 4 0-4 1-8 3-11z" fill="var(--flame)" />
            <path d="M14 14c1 3 5 5 5 9a5 5 0 0 1-10 0c0-3 3-5 5-9z" fill="var(--flame-core)" />
          </svg>
          {#if streak.current_days > 0}
            <span class="font-display text-2xl font-semibold">{streak.current_days} day streak</span>
          {:else}
            <span class="text-base font-medium">Ride a run today to start a streak.</span>
          {/if}
          <span class="flex items-center gap-1" title="{streak.freezes} freezes">
            {#each [0, 1, 2] as i (i)}
              <svg width="18" height="18" viewBox="0 0 18 18" aria-hidden="true"><path d="M9 1v16M2 5l14 8M2 13l14-8" stroke="var(--fluency-learned)" stroke-width="2" stroke-linecap="round" /><circle cx="9" cy="9" r="3" fill={i < streak.freezes ? 'var(--fluency-learned)' : 'var(--u-surface)'} stroke="var(--fluency-learned)" stroke-width="1.5" /></svg>
            {/each}
            <span class="ml-1 text-sm text-ink-2">{streak.freezes} {streak.freezes === 1 ? 'freeze' : 'freezes'}</span>
          </span>
        </div>
        {#if nudge}
          <p class="flex items-center gap-1.5 text-sm text-ink-2" data-testid="nudge">
            <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><path d="M7 0l1.6 5.4L14 7l-5.4 1.6L7 14l-1.6-5.4L0 7l5.4-1.6z" fill="var(--flame)" /></svg>
            {nudge.text}
          </p>
        {/if}
      </div>
    {/if}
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
      <div class="flex flex-col gap-4">
        <section aria-labelledby="mode-h" class="flex flex-wrap items-center gap-3">
          <h2 id="mode-h" class="text-sm font-semibold text-ink-2">Mode <span class="font-normal">(<Kbd>C</Kbd> / <Kbd>S</Kbd>)</span></h2>
          <Segmented label="Mode" value={mode} onchange={setMode} options={[{ value: 'classic', label: 'Classic' }, { value: 'speedrun', label: 'Speedrun' }]} />
          <span class="text-sm text-ink-2">{mode === 'classic' ? 'Endless ride, pips' : 'Clear the course fast'}</span>
        </section>

        <section aria-labelledby="banks-h">
          <h2 id="banks-h" class="mb-2 text-sm font-semibold text-ink-2">Question banks <span class="font-normal">(press <Kbd>1</Kbd>-<Kbd>9</Kbd>)</span></h2>
          <div role="radiogroup" aria-labelledby="banks-h" class="grid gap-3 sm:grid-cols-2">
            {#each banks as b, i (b.id)}
              {@const dc = defaults.get(b.id) ?? null}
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
                <span class="absolute top-3 right-3 flex items-center gap-1.5">
                  {#if dc?.record?.medal}<Medal medal={dc.record.medal} size={22} label={false} />{:else}<span class="text-2xs text-ink-2">No medal yet</span>{/if}
                  {#if b.id === selectedId}
                    <span class="grid size-6 place-items-center rounded-full bg-accent text-ink-inverse" aria-hidden="true">
                      <svg width="12" height="12" viewBox="0 0 12 12"><path d="m2.5 6.5 2.3 2.3L9.5 3.8" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" /></svg>
                    </span>
                  {/if}
                </span>
                <span class="pr-28 font-display text-lg font-semibold text-ink">{b.name}</span>
                <span class="flex flex-wrap gap-1">
                  {#each b.topics.slice(0, 4) as t (t.topic)}<Badge>{t.topic}</Badge>{/each}
                  {#if b.topics.length > 4}<Badge>+{b.topics.length - 4}</Badge>{/if}
                </span>
                <FluencyBar counts={b.fluency} compact />
                <span class="flex items-center justify-between text-sm text-ink-2">
                  <span>{int(b.item_count)} questions</span>
                  {#if mode === 'speedrun'}
                    <span class={dc?.record ? 'font-semibold text-ink' : ''}>{dc?.record ? `Best ${shortTime(dc.record.pb_ms)}` : 'No runs yet'}</span>
                  {:else}
                    <span class={b.rating != null ? 'font-semibold text-ink' : ''}>{b.rating != null ? `Your rating ${b.rating}` : 'Not rated yet'}</span>
                  {/if}
                </span>
              </button>
            {/each}
          </div>
        </section>
      </div>

      <aside class="u-card sticky top-20 flex flex-col gap-4 p-4" aria-labelledby="ready-h">
        <h2 id="ready-h" class="font-display text-lg font-semibold">{mode === 'speedrun' ? 'Ready to race' : 'Ready to ride'}</h2>
        <div>
          <div class="text-xs font-semibold tracking-wide text-ink-2 uppercase">Bank</div>
          <div id="selected-bank" class="mt-0.5 font-medium text-ink">{selected?.name ?? 'Pick a bank'}</div>
        </div>
        {#if mode === 'classic'}
          <PipPicker value={pips} onchange={setPips} />
          <Button variant="primary" class="h-10 text-base" aria-describedby="selected-bank" disabled={!selected} onclick={() => start()}>Start ride <Kbd>Enter</Kbd></Button>
          {#if vr}<Button class="h-10 text-base" disabled={!selected} onclick={() => start(false, true)} data-testid="start-vr">Ride in VR <Kbd>V</Kbd></Button>{/if}
          <p class="text-xs text-ink-2">Best on a keyboard. <Kbd>[</Kbd> <Kbd>]</Kbd> change pips.</p>
        {:else}
          <div class="flex flex-col gap-2" data-testid="course">
            {#if coursesError}
              <ErrorState message="Couldn't load the courses." onretry={() => selectedId && loadCourses(selectedId)} />
            {:else if !courses}
              <div aria-busy="true"><Skeleton width="70%" /></div>
            {:else if courses.items.length > 1}
              <Select label="Course" value={seed} onchange={(e) => setSeed((e.currentTarget as HTMLSelectElement).value)} options={courses.items.map((c) => ({ value: String(c.seed), label: courseLabel(c, selected) }))} />
            {:else if course}
              <span class="self-start rounded-pill bg-surface-2 px-3 py-1 text-sm font-medium">Course: {courseLabel(course, selected)}</span>
            {/if}
            {#if course}
              <dl class="grid grid-cols-2 gap-2 text-sm">
                <div><dt class="text-xs text-ink-2">Your best</dt><dd class="font-semibold">{course.record ? shortTime(course.record.pb_ms) : 'No runs yet'}</dd></div>
                <div><dt class="text-xs text-ink-2">Medal</dt><dd><Medal medal={course.record?.medal ?? null} size={20} /></dd></div>
              </dl>
              {#if course.next_medal}
                <p class="text-sm">{MEDAL_NAME[course.next_medal.medal ?? 'bronze']} {shortTime(course.next_medal.target_ms)}, {gapText(course.next_medal.gap_ms)} away.</p>
              {:else if course.record?.medal === 'diamond'}
                <p class="text-sm">Diamond. You hold the top medal.</p>
              {:else}
                <p class="text-sm">Bronze at {shortTime(course.medal_ms.bronze)}, Gold at {shortTime(course.medal_ms.gold)}.</p>
              {/if}
            {/if}
            <Button class="self-start" disabled={!selected} onclick={newCourse}>New course <Kbd>N</Kbd></Button>
          </div>
          <Button variant="primary" class="h-10 text-base" aria-describedby="selected-bank" disabled={!selected} onclick={() => start()}>Start speedrun <Kbd>Enter</Kbd></Button>
          {#if vr}<Button class="h-10 text-base" disabled={!selected} onclick={() => start(false, true)} data-testid="start-vr">Speedrun in VR <Kbd>V</Kbd></Button>{/if}
          <p class="text-xs text-ink-2">No health: a miss adds 5 seconds. <Kbd>R</Kbd> restarts instantly.</p>
        {/if}
        <a href="/trophies" onclick={link} class="text-sm font-medium text-accent-ink underline-offset-2 hover:underline">Trophy room <Kbd>T</Kbd></a>
        {#if lastRide}
          <div class="border-t border-line pt-3 text-sm">
            <div class="text-xs font-semibold tracking-wide text-ink-2 uppercase">Last ride</div>
            <div class="mt-1 font-medium">{lastRide.bank_name}</div>
            <div class="text-ink-2">Score {int(lastRide.score)} · {lastRide.gates} {lastRide.gates === 1 ? 'gate' : 'gates'} · Rating {lastRide.rating} (± {lastRide.rating_pm})</div>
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

<ConfirmDialog
  open={confirmNew}
  title="New course?"
  message="Times on this course stay saved, but a new course has its own personal best."
  confirmLabel="New course"
  cancelLabel="Keep this course"
  onconfirm={() => {
    confirmNew = false;
    start(true);
  }}
  oncancel={() => (confirmNew = false)}
/>

<style>
  .dim { opacity: 0.45; }
</style>
