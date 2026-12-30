<script lang="ts">
  import Chart from '../components/Chart.svelte';
  import Sentence from '../components/Sentence.svelte';
  import { engine } from '../lib/engine.svelte';
  import { SOURCE_LABEL, month, num, range } from '../lib/format';
  import type { Finding, ViewModel } from '../lib/protocol';
  import { ui } from '../lib/ui.svelte';
  let { view }: { view: ViewModel } = $props();

  const tells = $derived(view.tells);
  // The strongest finding is open on arrival; one open at a time.
  let open = $state<string | null>(null);
  let opened = false;
  $effect(() => {
    if (!opened && tells[0]) {
      open = tells[0].id;
      opened = true;
    }
  });
  let list = $state<HTMLOListElement>();
  const text = (f: Finding) => f.sentence.map((s) => s.v).join('');
  const def = (f: Finding) => view.definitions.find((d) => d.id === f.stat.definition);
  const unitOf = (f: Finding): string =>
    ({ initiation: 'conversations', reply_gap: 'replies', channel_move: 'messages', drift: 'messages', return: 'messages',
       late_night_shift: 'messages', meta_stale: 'likes and follows', meta_unlisted: 'likes and follows', peak_hour: 'actions',
       voice: 'messages', watching: 'views and actions' })[f.kind];
  const sources = $derived(
    view.exports.length === 0
      ? ''
      : [...new Set(view.exports.map((e) => SOURCE_LABEL[e.source]))].join(', ').replace(/, ([^,]*)$/, ' and $1') + ' files',
  );

  function onKey(e: KeyboardEvent) {
    if (!list) return;
    const buttons = Array.from(list.querySelectorAll<HTMLButtonElement>('button[data-finding]'));
    const i = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (i < 0) return;
    const go = (k: number) => {
      e.preventDefault();
      buttons[Math.max(0, Math.min(buttons.length - 1, k))]?.focus();
    };
    if (e.key === 'j' || e.key === 'ArrowDown') go(i + 1);
    else if (e.key === 'k' || e.key === 'ArrowUp') go(i - 1);
    else if (e.key === 'Escape') open = null;
  }
</script>

<header class="head">
  <h1 id="screen-title" tabindex="-1" class="serif text-2xl lg:text-3xl">Your tells</h1>
  <p class="text-sm text-muted">
    {#if view.sample}Sample data about a fictional person, Ines Duarte.{/if}
    {#if view.range}{month(view.range.from)} to {month(view.range.to)}.{/if}
  </p>
</header>

{#if tells.length === 0}
  <p class="serif mt-8 text-xl">Nothing stands out yet.</p>
  <p class="mt-2">
    Findings need at least a few months of messages. A Facebook, Instagram or WhatsApp export adds them.
  </p>
  <button type="button" class="btn btn-secondary mt-6" onclick={() => ui.go('coverage')}>Add files</button>
{:else}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ol bind:this={list} class="findings" onkeydown={onKey} aria-label="Findings, strongest first">
    {#each tells as f, fi (f.id)}
      {const isOpen = $derived(open === f.id)}
      {const d = $derived(def(f))}
      <li class={['finding', (isOpen) && 'open']}>
        <h2 class="serif sentence">
          <button
            type="button"
            data-finding={f.id}
            aria-expanded={isOpen}
            aria-controls="finding-{fi}"
            onclick={() => (open = isOpen ? null : f.id)}
          >
            <Sentence segs={f.sentence} />
          </button>
        </h2>
        <div class="reveal" id="finding-{fi}" inert={!isOpen}>
          <div class="reveal-inner">
            <div class="detail">
              <div class="min-w-0">
                <Chart chart={f.chart} label={text(f)} />
              </div>
              <dl class="facts">
                <dt>Sample</dt>
                <dd class="tnum">{num(f.stat.n)} {unitOf(f)}</dd>
                <dt>Dates</dt>
                <dd>{range(f.stat.range)}</dd>
                {#if f.stat.overlap}
                  <dt>Compared over</dt>
                  <dd>{range(f.stat.overlap)}, when all these exports have data</dd>
                {/if}
                {#if d}
                  <dt>Counted as</dt>
                  <dd>{d.text}</dd>
                {/if}
                <dt>Sources</dt>
                <dd><button type="button" class="link text-left" onclick={() => ui.go('coverage')}>{sources}</button></dd>
              </dl>
            </div>
            {#if f.screen !== 'tells'}
              <button type="button" class="link mt-4 text-sm" onclick={() => ui.go(f.screen)}>
                More in {({ rhythm: 'Rhythm', people: 'People', where: 'Where you talk', meta: 'According to Meta', watching: 'Watching', voice: 'Your voice', coverage: "What's in here", game: 'Call it', tells: 'Your tells' })[f.screen]}
              </button>
            {/if}
          </div>
        </div>
      </li>
    {/each}
  </ol>
  {#if tells.length < 5}<p class="mt-6 text-sm text-muted">More appear with more data.</p>{/if}
  <p class="mt-6 text-xs text-muted">Use j and k to move between findings, Enter to open one.</p>
{/if}
{#if engine.busy}<p class="mt-4 text-sm text-muted">Working it out</p>{/if}

<style>
  .head {
    display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 0.5rem 1.5rem;
    padding-bottom: 1rem; border-bottom: 1px solid var(--color-ink);
  }
  .findings { margin-top: 1.5rem; list-style: none; padding: 0; }
  .finding { border-bottom: 1px solid var(--color-rule); border-radius: 0; transition: background-color var(--duration-base) var(--ease-standard); }
  .finding.open {
    background: var(--color-sheet); border: 1px solid var(--color-rule); border-radius: var(--radius-lg);
    margin: 0 -2rem; padding: 0 2rem 1.5rem;
  }
  .sentence { font-size: var(--text-lg); line-height: var(--text-lg--line-height); font-weight: 400; }
  .sentence button { display: block; width: 100%; text-align: left; padding: 1.25rem 0; font: inherit; }
  .finding.open .sentence button { padding-top: 1.5rem; }
  .sentence button:hover { color: var(--color-accent); }
  .reveal { display: grid; grid-template-rows: 0fr; transition: grid-template-rows var(--duration-base) var(--ease-standard); }
  .open .reveal { grid-template-rows: 1fr; }
  .reveal-inner { overflow: hidden; min-height: 0; }
  .detail { display: grid; gap: 1.5rem; padding-top: 0.5rem; }
  .facts { display: grid; grid-template-columns: 7.5rem 1fr; gap: 0.5rem 1rem; font-size: var(--text-sm); align-content: start; }
  .facts dt { color: var(--color-muted); }
  @media (min-width: 64rem) {
    .sentence { font-size: var(--text-xl); line-height: var(--text-xl--line-height); }
    .detail { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 2.5rem; }
  }
  @media (max-width: 39.99rem) {
    .finding.open { margin: 0 -1rem; padding: 0 1rem 1.25rem; }
    .facts { grid-template-columns: 6.5rem 1fr; }
  }
</style>
