<script lang="ts">
  import { tick } from 'svelte';
  import type { Poi } from '../../api/types';
  import { KIND_LABEL } from '../../graph/engine';
  import { fmt, sci } from '../../graph/num';
  import Kbd from '../Kbd.svelte';
  import Button from '../Button.svelte';

  // Explanation popover for a point of interest: what was found, how (method, bracket,
  // iterations, residual), plus Label point / Copy value. Positioned by GraphCanvas.
  let {
    poi,
    curve,
    other,
    x,
    y,
    side,
    labelled,
    onlabel,
    oncopy,
    onclose,
  }: {
    poi: Poi;
    curve: string;
    other?: string;
    x: number;
    y: number;
    side: 'left' | 'right';
    labelled: boolean;
    onlabel: () => void;
    oncopy: () => void;
    onclose: () => void;
  } = $props();

  let box: HTMLDivElement | null = $state(null);
  const uid = $props.id();
  const title = $derived(KIND_LABEL[poi.kind] ?? 'Point');
  const big = $derived(
    poi.kind === 'y_intercept' ? `y ≈ ${fmt(poi.y, 4)}` : poi.kind.startsWith('extremum') ? `(${fmt(poi.x, 4)}, ${fmt(poi.y, 4)})` : `x ≈ ${fmt(poi.x, 4)}`,
  );
  const method = $derived(poi.explain.method === 'brent' ? 'Brent' : poi.explain.method === 'brent_minimize' ? 'Brent (minimise)' : 'Direct');
  const residualLabel = $derived(
    poi.kind === 'intersection' ? 'Residual |f(x) - g(x)|' : poi.kind.startsWith('extremum') ? 'Final bracket width' : 'Residual |f(x)|',
  );

  $effect(() => {
    void tick().then(() => box?.querySelector<HTMLElement>('button')?.focus());
  });

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    } else if (e.key === 'Tab' && box) {
      const f = Array.from(box.querySelectorAll<HTMLElement>('button'));
      const first = f[0];
      const last = f[f.length - 1];
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last?.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first?.focus();
      }
    }
  }
</script>

<div
  bind:this={box}
  role="dialog"
  aria-labelledby="poi-h-{uid}"
  tabindex="-1"
  class="poi-pop absolute z-20 w-[292px] rounded-[10px] border border-line-strong bg-surface p-4 shadow-[var(--shadow-pop)]"
  style="left: {x}px; top: {y}px"
  data-side={side}
  data-testid="poi-popover"
  {onkeydown}
>
  <span class="arrow" aria-hidden="true"></span>
  <div class="flex items-center justify-between">
    <h2 id="poi-h-{uid}" class="text-sm font-semibold">{title}</h2>
    <Kbd>Esc</Kbd>
  </div>
  <p class="num mt-1 text-lg font-semibold" aria-live="polite">{big}</p>
  <dl class="mt-3 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1.5 border-t border-line pt-3 text-xs">
    {#if poi.kind === 'intersection'}
      <dt class="text-ink-3">Solved</dt>
      <dd class="num truncate text-right" title="{curve} and {other ?? 'another curve'}">f(x) - g(x) = 0</dd>
      <dt class="text-ink-3">Curves</dt>
      <dd class="num truncate text-right">{curve}{other ? `, ${other}` : ''}</dd>
    {:else}
      <dt class="text-ink-3">Curve</dt>
      <dd class="num truncate text-right" title={curve}>{curve}</dd>
    {/if}
    <dt class="text-ink-3">Method</dt>
    <dd class="num text-right">{method}</dd>
    {#if poi.explain.bracket}
      <dt class="text-ink-3">Bracket</dt>
      <dd class="num text-right">[{fmt(poi.explain.bracket[0] ?? 0, 4)}, {fmt(poi.explain.bracket[1] ?? 0, 4)}]</dd>
    {/if}
    <dt class="text-ink-3">Iterations</dt>
    <dd class="num text-right">{poi.explain.iterations}</dd>
    <dt class="text-ink-3">{residualLabel}</dt>
    <dd class="num text-right">{sci(poi.explain.residual)}</dd>
  </dl>
  {#if poi.explain.note}<p class="mt-2 text-xs text-ink-2">{poi.explain.note}</p>{/if}
  <div class="mt-3 flex gap-2">
    <Button size="sm" variant="primary" onclick={onlabel}>{labelled ? 'Remove label' : 'Label point'}</Button>
    <Button size="sm" onclick={oncopy}>Copy value</Button>
  </div>
</div>

<style>
  .poi-pop {
    animation: pop 160ms var(--ease-out-quick);
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }
  .arrow {
    position: absolute;
    top: 26px;
    width: 10px;
    height: 10px;
    background: var(--u-surface);
    border: 1px solid var(--u-line-strong);
    transform: rotate(45deg);
  }
  [data-side='right'] .arrow {
    left: -6px;
    border-top: none;
    border-right: none;
  }
  [data-side='left'] .arrow {
    right: -6px;
    border-bottom: none;
    border-left: none;
  }
</style>
