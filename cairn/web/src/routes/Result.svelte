<script lang="ts">
  import { api, ApiError, unwrap } from '../lib/api/client';
  import type { Trace } from '../lib/api/types';
  import TraceAnnotations from '../lib/charts/TraceAnnotations.svelte';
  import TraceChart from '../lib/charts/TraceChart.svelte';
  import Banner from '../lib/components/Banner.svelte';
  import Button from '../lib/components/Button.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import TierChip from '../lib/components/TierChip.svelte';
  import { fmtDateLong, fmtTheta, ordinal } from '../lib/format';
  import { hasModifier, isTyping } from '../lib/shortcuts';

  let { sessionId }: { sessionId: string } = $props();
  let t = $state<Trace | null>(null);
  let loading = $state(true);
  let error = $state(false);
  let upto = $state(0);
  let playing = $state(false);
  let hovered = $state<number | null>(null);

  async function load() {
    loading = true;
    error = false;
    try {
      t = await unwrap(api.GET('/api/v1/test-sessions/{sessionId}/trace', { params: { path: { sessionId } } }));
      upto = t.steps.length;
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 401)) error = true;
    } finally {
      loading = false;
    }
  }
  $effect(() => {
    void load();
  });
  $effect(() => {
    document.title = `Result${t ? ` · ${t.student.first_name}` : ''} · Cairn`;
  });

  const kindLabel = $derived(t ? (t.kind === 'screening' ? 'Screening' : 'Probe') : '');
  const shownSteps = $derived(t ? t.steps.slice(0, upto) : []);
  const atEnd = $derived(!!t && upto >= t.steps.length);
  const simulated = $derived(t?.answer_mode === 'simulated');
  const trueTheta = $derived(t?.steps.find((s) => s.true_theta !== null)?.true_theta ?? null);

  let timer: ReturnType<typeof setInterval> | undefined;
  function play() {
    if (!t) return;
    if (playing) {
      playing = false;
      clearInterval(timer);
      return;
    }
    if (atEnd) upto = 0;
    playing = true;
    timer = setInterval(() => {
      if (!t || upto >= t.steps.length) {
        playing = false;
        clearInterval(timer);
        return;
      }
      upto += 1;
    }, 500);
  }
  $effect(() => () => clearInterval(timer));

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || hasModifier(e) || !t) return;
    const target = e.target as HTMLElement;
    const onSlider = target instanceof HTMLInputElement && target.type === 'range';
    if (e.key === ' ' && (onSlider || (!isTyping(e) && !target.closest('button, a')))) {
      e.preventDefault();
      play();
    }
  }
</script>

<svelte:window {onkeydown} />

{#if loading}
  <h1 class="sr-only">Result</h1>
  <p class="text-muted" aria-busy="true">Loading trace…</p>
{:else if error || !t}
  <h1 class="mb-4 font-display text-2xl font-extrabold">Result</h1>
  <Banner message="Could not load this result." onretry={load} />
{:else}
  <header class="mb-6 flex flex-wrap items-end justify-between gap-4">
    <div>
      <p class="text-sm text-muted"><a class="link" href="/students/{t.student.id}">{t.student.first_name} {t.student.last_name}</a></p>
      <h1 class="font-display text-2xl font-extrabold">{kindLabel}{t.window_name ? `, ${t.window_name}` : ''}</h1>
      <p class="text-sm text-muted">{fmtDateLong(t.completed_at ?? t.created_at)}{#if simulated} · Simulated student{trueTheta !== null ? ` (true θ ${fmtTheta(trueTheta)})` : ''}, not counted{/if}</p>
    </div>
    <a href="/students/{t.student.id}" class="inline-flex h-9 items-center gap-2 rounded-md border border-border-strong bg-surface px-4 text-sm font-semibold hover:border-accent"><Icon name="chevron-left" />Back to student</a>
  </header>

  {#if !t.result}
    <div class="card flex flex-col items-start gap-3 p-6">
      <p>This test is not finished yet.</p>
      {#if t.status === 'in_progress'}<a class="link" href="/test/{t.session_id}">Resume the test</a>{/if}
    </div>
  {:else}
    <div class="grid gap-6 lg:grid-cols-12">
      <section class="card flex flex-col gap-4 p-6 lg:col-span-4" aria-labelledby="score-h">
        <h2 id="score-h" class="eyebrow">Cairn Scale</h2>
        <p class="flex items-baseline gap-3"><span class="font-display text-6xl font-extrabold num" data-testid="result-cs">{t.result.cs}</span><span class="text-xl text-muted num">± {t.result.cs_se}</span></p>
        <div class="flex flex-wrap items-center gap-3">
          {#if t.result.tier}<TierChip tier={t.result.tier} />{/if}
          {#if t.result.percentile !== null}<span class="text-sm">{ordinal(t.result.percentile)} percentile</span>{:else}<span class="text-sm text-muted">Probes are not normed.</span>{/if}
        </div>
        <dl class="grid grid-cols-3 gap-2 border-t border-border pt-4 font-mono text-sm">
          <div><dt class="eyebrow font-sans">θ</dt><dd>{fmtTheta(t.result.theta)}</dd></div>
          <div><dt class="eyebrow font-sans">SE</dt><dd>{t.result.se.toFixed(2)}</dd></div>
          <div><dt class="eyebrow font-sans">Items</dt><dd>{t.steps.length}</dd></div>
        </dl>
        {#if t.stop}
          <p class="flex items-start gap-2 rounded-md bg-accent-soft px-4 py-3 text-sm font-semibold" role="status"><span aria-hidden="true" class="tier-glyph text-accent" data-tier="4"></span>{t.stop.message}</p>
        {/if}
        <p class="text-xs text-muted">Rasch 1PL · EAP · prior N({fmtTheta(t.engine.prior_mean)}, {t.engine.prior_sd.toFixed(0)}) · stop at SE &lt; {t.engine.se_target.toFixed(2)}, {t.engine.min_items}–{t.engine.max_items} items</p>
      </section>

      <section class="card flex flex-col p-6 lg:col-span-8" aria-labelledby="replay-h">
        <h2 id="replay-h" class="mb-3 font-display text-lg font-extrabold">Ability trace</h2>
        <TraceChart steps={t.steps} engine={t.engine} {upto} stopped={atEnd} bind:hovered height={260} pulse={false} />
        <div class="mt-4 flex items-center gap-3">
          <Button size="sm" onclick={play} aria-label={playing ? 'Pause replay' : 'Play replay at 2x'}><Icon name={playing ? 'pause' : 'play'} />{playing ? 'Pause' : 'Play'}</Button>
          <input type="range" min="0" max={t.steps.length} step="1" bind:value={upto} aria-label="Replay item" aria-valuetext="Item {upto} of {t.steps.length}" class="flex-1 accent-accent" />
          <span class="w-20 text-right font-mono text-sm num">{upto} / {t.steps.length}</span>
        </div>
        <p class="mt-1 text-xs text-muted">Drag or use ← → to step; Space plays at 2x.</p>
        <div class="mt-4 max-h-[28rem] overflow-y-auto rounded-md border border-border">
          <TraceAnnotations steps={shownSteps} bind:hovered live={false} />
        </div>
      </section>
    </div>
  {/if}
{/if}
