<script lang="ts">
  /**
   * Scrubbable term slider (components.md "Slider"): 4 px track, accent fill, ruler ticks every 10%,
   * 12×18 tab thumb. role="slider" with aria-valuetext. ←/→ step, Shift/PageUp/PageDown ×10,
   * Home/End bounds. Linear or log scale. Emits on every move; `onsettle` on release.
   */
  interface Props {
    label: string;
    labelledby?: string;
    value: number;
    min: number;
    max: number;
    scale?: 'linear' | 'log';
    /** Step for keyboard and snapping, may depend on the current value. */
    step: number | ((v: number) => number);
    format: (v: number) => string;
    tickFormat?: (v: number) => string;
    valuetext?: (v: number) => string;
    oninput: (v: number) => void;
    onsettle?: (v: number) => void;
    traceField?: string;
    traced?: boolean;
    showLabels?: boolean;
    marks?: { value: number; label: string }[];
    id?: string;
  }
  let {
    label,
    labelledby,
    value,
    min,
    max,
    scale = 'linear',
    step,
    format,
    tickFormat,
    valuetext,
    oninput,
    onsettle,
    traceField,
    traced = false,
    showLabels = true,
    marks = [],
    id,
  }: Props = $props();

  let track: HTMLDivElement | undefined = $state();
  let dragging = $state(false);

  const lmin = $derived(Math.log(Math.max(min, 1e-9)));
  const lmax = $derived(Math.log(max));
  function toT(v: number): number {
    const c = Math.min(max, Math.max(min, v));
    if (scale === 'log') return (Math.log(Math.max(c, 1e-9)) - lmin) / (lmax - lmin);
    return (c - min) / (max - min || 1);
  }
  function fromT(t: number): number {
    const c = Math.min(1, Math.max(0, t));
    return scale === 'log' ? Math.exp(lmin + c * (lmax - lmin)) : min + c * (max - min);
  }
  function stepAt(v: number): number {
    return typeof step === 'function' ? step(v) : step;
  }
  function snap(v: number): number {
    const s = stepAt(v);
    const snapped = Math.round(v / s) * s;
    return Math.min(max, Math.max(min, Number(snapped.toPrecision(12))));
  }

  const t = $derived(toT(value));
  const pct = $derived(`${(t * 100).toFixed(3)}%`);

  function setFromClientX(x: number) {
    if (!track) return;
    const r = track.getBoundingClientRect();
    const v = snap(fromT((x - r.left) / r.width));
    if (v !== value) oninput(v);
  }
  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    dragging = true;
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    setFromClientX(e.clientX);
    thumb?.focus();
  }
  function move(e: PointerEvent) {
    if (dragging) setFromClientX(e.clientX);
  }
  function up() {
    if (!dragging) return;
    dragging = false;
    onsettle?.(value);
  }
  let thumb: HTMLDivElement | undefined = $state();
  let settleTimer: ReturnType<typeof setTimeout> | null = null;

  function key(e: KeyboardEvent) {
    const big = e.shiftKey;
    let next = value;
    const s = stepAt(value);
    switch (e.key) {
      case 'ArrowRight':
      case 'ArrowUp':
        next = value + s * (big ? 10 : 1);
        break;
      case 'ArrowLeft':
      case 'ArrowDown':
        next = value - stepAt(Math.max(min, value - s)) * (big ? 10 : 1);
        break;
      case 'PageUp':
        next = value + s * 10;
        break;
      case 'PageDown':
        next = value - s * 10;
        break;
      case 'Home':
        next = min;
        break;
      case 'End':
        next = max;
        break;
      default:
        return;
    }
    e.preventDefault();
    next = snap(next);
    if (next !== value) oninput(next);
    if (settleTimer) clearTimeout(settleTimer);
    settleTimer = setTimeout(() => onsettle?.(next), 300);
  }

  const mid = $derived(scale === 'log' ? Math.exp((lmin + lmax) / 2) : (min + max) / 2);
  const tf = $derived(tickFormat ?? format);
</script>

<div class="select-none" data-trace-field={traceField}>
  <div
    bind:this={track}
    class="relative h-6 cursor-pointer touch-none"
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={up}
    role="presentation"
  >
    <div class="absolute top-2 right-0 left-0 h-1 rounded-xs bg-surface-sunken shadow-[inset_0_0_0_1px_var(--color-border)]"></div>
    <div class="absolute top-2 left-0 h-1 rounded-xs {traced ? 'bg-trace-line' : 'bg-accent'}" style="width:{pct}"></div>
    <div class="ruler absolute top-[15px] right-0 left-0 h-1.5" aria-hidden="true"></div>
    {#each marks as m (m.value)}
      <span class="absolute top-[13px] h-2.5 w-px bg-text-muted" style="left:{(toT(m.value) * 100).toFixed(3)}%" title={m.label} aria-hidden="true"></span>
    {/each}
    <div
      bind:this={thumb}
      {id}
      role="slider"
      tabindex="0"
      aria-label={labelledby ? undefined : label}
      aria-labelledby={labelledby}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      aria-valuetext={valuetext ? valuetext(value) : format(value)}
      aria-orientation="horizontal"
      class="thumb absolute top-px -ml-1.5 h-[18px] w-3 rounded-[3px] border-[1.5px] border-accent bg-surface-raised shadow-md outline-none {dragging ? 'dragging' : ''}"
      style="left:{pct}"
      onkeydown={key}
    ></div>
  </div>
  {#if showLabels}
    <div class="num -mt-0.5 flex justify-between text-2xs leading-3 text-text-muted" aria-hidden="true">
      <span>{tf(min)}</span>
      <span class="flex items-center gap-1">{tf(mid)}{#if scale === 'log'}<span class="rounded-pill border border-border px-1 text-[9.5px] leading-3">log</span>{/if}</span>
      <span>{tf(max)}</span>
    </div>
  {/if}
</div>

<style>
  .ruler {
    background-image: linear-gradient(90deg, var(--color-border-strong) 1px, transparent 1px);
    background-size: 10% 100%;
  }
  .ruler::after {
    content: '';
    position: absolute;
    inset: 0 -1px 0 auto;
    width: 1px;
    background: var(--color-border-strong);
  }
  .thumb {
    transition:
      width var(--duration-instant),
      height var(--duration-instant),
      box-shadow var(--duration-fast);
  }
  .thumb::after {
    content: '';
    position: absolute;
    left: 50%;
    top: 3.5px;
    bottom: 3.5px;
    width: 1.5px;
    margin-left: -0.75px;
    background: var(--color-accent);
  }
  .thumb:hover {
    width: 14px;
    height: 20px;
    margin-left: -7px;
    top: 0;
  }
  .thumb.dragging,
  .thumb:focus-visible {
    box-shadow:
      0 0 0 3px var(--color-accent-soft),
      var(--shadow-md);
  }
  .thumb:focus-visible {
    outline: 2px solid var(--color-focus);
    outline-offset: 2px;
  }
</style>
