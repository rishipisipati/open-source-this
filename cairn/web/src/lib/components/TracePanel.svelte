<script lang="ts">
  import { Tween } from 'svelte/motion';
  import { cubicOut } from 'svelte/easing';
  import type { Trace, TraceStep } from '../api/types';
  import TraceAnnotations from '../charts/TraceAnnotations.svelte';
  import TraceChart from '../charts/TraceChart.svelte';
  import { fmtTheta } from '../format';
  import Button from './Button.svelte';
  import Icon from './Icon.svelte';
  import Segmented from './Segmented.svelte';

  export type Speed = '1' | '2' | '5' | 'instant';
  interface Props {
    trace: Trace | null;
    steps: TraceStep[];
    loading: boolean;
    error: boolean;
    gradeLabel: string;
    stopped: { message: string } | null;
    simAllowed: boolean;
    simBlockedReason: string | null;
    running: boolean;
    busy: boolean;
    trueTheta: number;
    speed: Speed;
    onclose: () => void;
    onretry: () => void;
    onstep: () => void;
    onrun: () => void;
    onreset: () => void;
    onresult: () => void;
  }
  let {
    trace,
    steps,
    loading,
    error,
    gradeLabel,
    stopped,
    simAllowed,
    simBlockedReason,
    running,
    busy,
    trueTheta = $bindable(),
    speed = $bindable(),
    onclose,
    onretry,
    onstep,
    onrun,
    onreset,
    onresult,
  }: Props = $props();

  const engine = $derived(trace?.engine ?? null);
  const last = $derived(steps[steps.length - 1]);
  const theta = $derived(last?.theta_after ?? engine?.start_theta ?? 0);
  const se = $derived(last?.se_after ?? engine?.prior_sd ?? 1);
  const reduce = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  const tTheta = new Tween(0, { duration: reduce ? 0 : 250, easing: cubicOut });
  const tSe = new Tween(1, { duration: reduce ? 0 : 250, easing: cubicOut });
  $effect(() => {
    void tTheta.set(theta);
    void tSe.set(se);
  });
  const seStart = $derived(engine?.prior_sd ?? 1);
  const seTarget = $derived(engine?.se_target ?? 0.3);
  const progress = $derived(Math.max(0, Math.min(1, (seStart - se) / (seStart - seTarget || 1))));
  const priorText = $derived(
    engine ? `prior N(${fmtTheta(engine.prior_mean)}, ${engine.prior_sd.toFixed(0)})` : 'prior N(grade mean, 1)',
  );
  let hovered = $state<number | null>(null);
</script>

<aside aria-label="Ability trace" class="trace-panel flex h-dvh flex-col border-l border-border bg-surface">
  <header class="flex items-start justify-between gap-3 px-6 pt-5 pb-3">
    <div>
      <h2 class="font-display text-xl font-extrabold">Ability trace</h2>
      <p class="text-sm text-muted" title={engine ? (engine.prior_source === 'last_screening' ? 'Prior centred on the last screening' : `Prior centred on the grade ${gradeLabel} mean`) : undefined}>Rasch 1PL · EAP · {priorText}</p>
    </div>
    <button type="button" class="icon-btn" aria-label="Close ability trace" aria-keyshortcuts="t" onclick={onclose}><Icon name="close" /></button>
  </header>

  {#if error}
    <div class="px-6"><p role="alert" class="rounded-md bg-danger-soft px-3 py-2 text-sm">Could not load the trace. <button type="button" class="link" onclick={onretry}>Try again</button></p></div>
  {/if}

  <div class="px-6" aria-busy={loading}>
    <dl class="grid grid-cols-[1.1fr_1fr_0.8fr] gap-2">
      <div><dt class="eyebrow">Ability θ</dt><dd class="font-mono text-3xl font-medium num" data-testid="readout-theta">{fmtTheta(tTheta.current)}</dd></div>
      <div><dt class="eyebrow">Cairn Scale</dt><dd class="font-mono text-3xl font-medium num">{last ? last.cs_after : '–'}</dd></div>
      <div><dt class="eyebrow">SE</dt><dd class="font-mono text-3xl font-medium num" data-testid="readout-se">{tSe.current.toFixed(2)}</dd></div>
    </dl>
    <div class="mt-2">
      <div class="relative h-1.5 rounded-pill bg-bg-sunk" role="progressbar" aria-label="SE toward stop target" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(progress * 100)} aria-valuetext="SE {se.toFixed(2)}, stops below {seTarget.toFixed(2)}">
        <div class="h-full rounded-pill bg-accent transition-[width] duration-300" style="width: {progress * 100}%"></div>
        <div class="absolute -top-1 right-[4%] h-3.5 w-0.5 bg-text" aria-hidden="true"></div>
      </div>
      <div class="mt-1 flex justify-between text-xs text-muted"><span>SE {seStart.toFixed(2)} at start</span><span>stop below {seTarget.toFixed(2)}</span></div>
    </div>
    <div class="mt-3">
      {#if loading && !trace}<div class="skeleton h-56 rounded-md"></div>{:else}<TraceChart {steps} {engine} stopped={!!stopped} bind:hovered />{/if}
    </div>
  </div>

  <div class="mt-3 min-h-0 flex-1 overflow-y-auto border-t border-border">
    {#if stopped}
      <div class="flex flex-col gap-3 border-b border-border bg-accent-soft px-6 py-4" role="status">
        <p class="flex items-start gap-2 text-sm font-semibold"><span aria-hidden="true" class="tier-glyph text-accent" data-tier="4"></span>{stopped.message}</p>
        <div><Button variant="primary" size="sm" onclick={onresult}>See result</Button></div>
      </div>
    {/if}
    <TraceAnnotations {steps} bind:hovered />
  </div>

  <div role="group" aria-labelledby="sim-h" class="sticky bottom-0 border-t border-border bg-surface-2 px-6 py-4">
    <div class="flex items-center justify-between gap-2">
      <h3 id="sim-h" class="eyebrow">Simulate student</h3>
      <Button variant="ghost" size="sm" class="-mr-2" disabled={busy && !running} onclick={onreset}><Icon name="reset" size={14} />Reset</Button>
    </div>
    {#if !simAllowed && simBlockedReason}<p class="text-xs text-muted">{simBlockedReason}</p>{/if}
    <div class="mt-1 flex items-center gap-3">
      <label class="flex-1">
        <span class="sr-only">True ability</span>
        <input type="range" min="-3" max="3" step="0.1" bind:value={trueTheta} disabled={!simAllowed || running} aria-valuetext="θ {trueTheta.toFixed(1)}" class="w-full accent-accent" />
      </label>
      <span class="font-mono text-sm whitespace-nowrap">true θ {fmtTheta(trueTheta)}</span>
    </div>
    <div class="mt-3 flex items-center gap-1.5">
      <Button size="sm" kbd="S" disabled={!simAllowed || running || busy} onclick={onstep}>Step</Button>
      <Button size="sm" variant="primary" kbd="R" disabled={!simAllowed && !running} onclick={onrun}>{running ? 'Pause' : 'Run'}</Button>
      <div class="ml-auto"><Segmented label="Speed" size="sm" bind:value={speed} options={[{ value: '1', label: '1x' }, { value: '2', label: '2x' }, { value: '5', label: '5x' }, { value: 'instant', label: 'Instant' }]} /></div>
    </div>
  </div>
</aside>

<style>
  .trace-panel { width: var(--trace-width); flex-shrink: 0; }
  @media (max-width: 1099px) {
    .trace-panel { position: fixed; inset-block: 0; right: 0; z-index: 40; max-width: 100vw; box-shadow: var(--shadow-lg); }
  }
</style>
