<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { APP_NAME } from './lib/brand';
  import { engine } from './lib/engine.svelte';
  import { SCREENS, ui } from './lib/ui.svelte';
  import Switch from './components/Switch.svelte';
  import Toast from './components/Toast.svelte';
  import ProgressOverlay from './overlays/ProgressOverlay.svelte';
  import WhoIsYou from './overlays/WhoIsYou.svelte';
  import DateOrderPrompt from './overlays/DateOrderPrompt.svelte';
  import TimezonePicker from './overlays/TimezonePicker.svelte';
  import Start from './screens/Start.svelte';
  import Tells from './screens/Tells.svelte';
  import Rhythm from './screens/Rhythm.svelte';
  import People from './screens/People.svelte';
  import Where from './screens/Where.svelte';
  import Meta from './screens/Meta.svelte';
  import Watching from './screens/Watching.svelte';
  import Voice from './screens/Voice.svelte';
  import Coverage from './screens/Coverage.svelte';
  import Game from './screens/Game.svelte';

  onMount(() => {
    if (location.search === '?wiped') {
      engine.toast = 'Everything was wiped. Your original files are untouched.';
      history.replaceState(null, '', location.pathname);
    }
    engine.start();
  });

  const view = $derived(engine.view);
  const loaded = $derived(view !== null && view.state === 'ready');
  const showStart = $derived(!loaded && engine.status !== 'crashed' && !engine.rebuilding);
  const pendingDates = $derived(view?.prompts.dateOrder.filter((p) => p.answer === null) ?? []);
  const pendingWho = $derived(
    view?.prompts.whoIsYou.filter(
      (p) => p.answer === null && !engine.choices.me.some((m) => m.threadKey === p.threadKey),
    ) ?? [],
  );
  const prompted = new Set<string>();
  // Prompts open by themselves after an import; Esc puts them away until asked for again.
  $effect(() => {
    if (engine.status !== 'ready') return;
    const fresh = pendingWho.filter((p) => !prompted.has(p.threadKey));
    if (fresh.length === 0) return;
    for (const p of fresh) prompted.add(p.threadKey);
    ui.whoIsYouOpen = true;
  });

  // On every section change, focus the new h1.
  $effect(() => {
    if (ui.navCount === 0) return;
    void tick().then(() => document.getElementById('screen-title')?.focus());
  });

  // Arriving with data: start on Your tells.
  let wasLoaded = false;
  $effect(() => {
    if (loaded && !wasLoaded) ui.go('tells');
    wasLoaded = loaded;
  });
</script>

<a href="#main" class="skip">Skip to content</a>

{#if showStart}
  <main id="main" class="mx-auto max-w-[640px] px-4 py-12 sm:py-20">
    <Start />
    <p class="mt-16 text-xs text-muted">Not affiliated with Meta.</p>
  </main>
{:else if engine.rebuilding && !view}
  <main id="main" class="mx-auto max-w-[640px] px-4 py-20">
    <h1 id="screen-title" tabindex="-1" class="serif text-3xl">Working it out</h1>
  </main>
{:else if engine.status === 'crashed' && !loaded}
  <main id="main" class="mx-auto max-w-[640px] px-4 py-20">
    <h1 id="screen-title" tabindex="-1" class="serif text-3xl">Something went wrong</h1>
    <p class="mt-4">Reading stopped unexpectedly. Your files were not changed.</p>
    <button type="button" class="btn btn-primary mt-6" onclick={() => engine.wipeEverything()}>Start again</button>
  </main>
{:else if view}
  <div class="shell">
    <header class="topbar">
      <span class="serif text-xl font-semibold">{APP_NAME}</span>
      <div class="flex items-center gap-2">
        <button type="button" class="btn btn-secondary" onclick={() => engine.wipeEverything()}>Wipe everything</button>
        <button
          type="button"
          class="btn btn-secondary"
          aria-expanded={ui.menuOpen}
          aria-controls="sections-sheet"
          onclick={() => (ui.menuOpen = !ui.menuOpen)}>Sections</button
        >
      </div>
    </header>

    <aside class={['rail', (ui.menuOpen) && 'open']} id="sections-sheet">
      <span class="serif hidden px-4 text-3xl font-semibold lg:block">{APP_NAME}</span>
      <nav aria-label="Sections" class="mt-0 lg:mt-8">
        <ul class="grid gap-1">
          {#each SCREENS as s (s.id)}
            <li>
              <button
                type="button"
                class="navitem"
                aria-current={ui.screen === s.id ? 'page' : undefined}
                onclick={() => ui.go(s.id)}>{s.label}</button
              >
            </li>
          {/each}
        </ul>
      </nav>
      <div class="mt-8 grid gap-4 px-4 lg:mt-auto">
        <Switch label="Hide names" checked={engine.choices.hideNames} onchange={(on) => engine.setHideNames(on)} />
        <button type="button" class="btn btn-secondary hidden w-full lg:inline-flex" onclick={() => engine.wipeEverything()}
          >Wipe everything</button
        >
        <p class="hidden text-xs text-muted lg:block">Not affiliated with Meta.</p>
      </div>
    </aside>

    <main id="main" class="content">
      <div class="max-w-[960px]">
        {#if engine.busy}<p class="sr-only" role="status">Working it out</p>{/if}
        {#if engine.status === 'crashed'}
          <p class="mb-6 text-danger" role="alert">
            Reading stopped unexpectedly. Your files were not changed. Wipe everything to start again.
          </p>
        {/if}
        {#if ui.screen === 'tells'}<Tells {view} />
        {:else if ui.screen === 'rhythm'}<Rhythm {view} />
        {:else if ui.screen === 'people'}<People {view} />
        {:else if ui.screen === 'where'}<Where {view} />
        {:else if ui.screen === 'meta'}<Meta {view} />
        {:else if ui.screen === 'watching'}<Watching {view} />
        {:else if ui.screen === 'voice'}<Voice {view} />
        {:else if ui.screen === 'coverage'}<Coverage {view} />
        {:else if ui.screen === 'game'}<Game {view} />
        {/if}
        <footer class={['mt-16 border-t border-rule pt-4 text-xs text-muted', !(view.sample && ui.screen !== 'tells') && 'lg:hidden']}>
          {#if view.sample && ui.screen !== 'tells'}<p class="mb-1">Sample data about a fictional person, Ines Duarte.</p>{/if}
          <p class="lg:hidden">Not affiliated with Meta.</p>
        </footer>
      </div>
    </main>
  </div>
{/if}

{#if engine.status === 'importing'}
  <ProgressOverlay />
{:else if engine.status === 'ready' && view}
  {#if pendingDates.length > 0}
    <DateOrderPrompt prompt={pendingDates[0]!} />
  {:else if ui.whoIsYouOpen && pendingWho.length > 0}
    <WhoIsYou prompts={pendingWho} hideNames={engine.choices.hideNames} />
  {/if}
  {#if ui.timezoneOpen}<TimezonePicker current={engine.choices.tz} />{/if}
{/if}

<Toast message={engine.toast} ondone={() => (engine.toast = null)} />

<style>
  .skip {
    position: absolute; left: 1rem; top: -4rem; z-index: 50; padding: 0.5rem 1rem;
    background: var(--color-ink); color: var(--color-paper); border-radius: var(--radius-md);
  }
  .skip:focus { top: 1rem; }
  .shell { min-height: 100dvh; }
  .topbar {
    position: sticky; top: 0; z-index: 30; display: flex; align-items: center; justify-content: space-between;
    gap: 0.5rem; padding: 0.5rem 1rem; background: var(--color-paper); border-bottom: 1px solid var(--color-rule);
  }
  .rail { display: none; }
  .rail.open {
    display: flex; flex-direction: column; position: sticky; top: 57px; z-index: 20;
    padding: 1rem 0 1.5rem; background: var(--color-sheet); border-bottom: 1px solid var(--color-rule);
  }
  .navitem {
    display: block; width: 100%; text-align: left; padding: 0.5rem 1rem; min-height: 2.5rem;
    border-radius: var(--radius-md); border: 1px solid transparent; font-size: var(--text-sm);
  }
  .navitem:hover { background: var(--color-sheet); }
  .navitem[aria-current='page'] { background: var(--color-sheet); border-color: var(--color-rule); font-weight: 600; }
  .content { padding: 1.5rem 1rem 3rem; }
  @media (min-width: 64rem) {
    .shell { display: grid; grid-template-columns: 256px minmax(0, 1fr); }
    .topbar { display: none; }
    .rail, .rail.open {
      display: flex; flex-direction: column; position: sticky; top: 0; height: 100dvh;
      padding: 2rem 1rem 1.5rem; background: transparent; border-right: 1px solid var(--color-rule); border-bottom: 0;
    }
    .rail .navitem { padding: 0.5rem 1rem; }
    .content { padding: 2rem 4rem 3rem; }
  }
</style>
