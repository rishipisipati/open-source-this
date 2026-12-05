<script lang="ts" module>
  import type { SliderBounds, Table } from '../../api/types';
  /** Everything a row can ask its list to do. Read-only lists implement the slider/visibility subset. */
  export interface RowOps {
    text(id: string, text: string): void;
    enter(id: string): void;
    move(id: string, dir: -1 | 1): void;
    reorder(id: string, dir: -1 | 1): void;
    remove(id: string): void;
    escape(): void;
    toggleHidden(id: string): void;
    style(id: string, s: 'solid' | 'dashed' | 'dotted'): void;
    duplicate(id: string): void;
    addSlider(name: string, afterId: string): void;
    slider(id: string, name: string, value: number, commit: boolean): void;
    bounds(id: string, b: SliderBounds): void;
    /** Toggle playback, starting from the value the row shows now. */
    play(id: string, from: number): void;
    speed(id: string, s: number): void;
    table(id: string, t: Table): void;
    focus(id: string): void;
  }
</script>

<script lang="ts">
  import type { Expression, ExpressionResult } from '../../api/types';
  import { fmtStep } from '../../graph/num';
  import Latex from './Latex.svelte';
  import RowMenu, { type MenuItem } from './RowMenu.svelte';
  import TableEditor from './TableEditor.svelte';
  import RegressionCard from './RegressionCard.svelte';

  let {
    expr,
    index,
    result,
    fits = [],
    active = false,
    readonly = false,
    playing = false,
    speed = 1,
    liveValue = null,
    ops,
  }: {
    expr: Expression;
    index: number;
    result?: ExpressionResult;
    /** Regression results fitted to this row's table (rendered under the table). */
    fits?: { model: string; result: ExpressionResult }[];
    active?: boolean;
    readonly?: boolean;
    playing?: boolean;
    speed?: number;
    liveValue?: number | null;
    ops: RowOps;
  } = $props();

  let input: HTMLInputElement | null = $state(null);
  let scrollLeft = $state(0);

  const err = $derived(result?.kind === 'error' || result?.error ? result?.error : undefined);
  // A feature the share link's assessment profile turned off: a calm locked state, not a syntax error.
  const locked = $derived(err?.code === 'disabled_feature');
  const isSlider = $derived(result?.kind === 'variable' && result.slider != null);
  const slot = $derived(isSlider ? null : (expr.color ?? null));
  const swatchColor = $derived(slot ? `var(--u-curve-${slot})` : 'var(--u-ink-3)');
  const hidden = $derived(Boolean(expr.hidden));
  const showPreview = $derived(Boolean(result?.latex) && result?.latex !== expr.text && !err);
  const bounds = $derived<SliderBounds | null>(expr.slider ?? (result?.slider ? { min: result.slider.min, max: result.slider.max, step: result.slider.step } : null));
  // The value the user just set wins until the engine reports a new value for this row.
  let localValue = $state<number | null>(null);
  const engineValue = $derived(result?.slider?.value);
  $effect(() => {
    void engineValue;
    localValue = null;
  });
  const value = $derived(liveValue ?? localValue ?? engineValue ?? 0);
  function setValue(v: number, commit: boolean) {
    localValue = v;
    ops.slider(expr.id, result?.slider?.name ?? 'a', v, commit);
  }
  const pct = $derived(bounds ? Math.max(0, Math.min(100, ((value - bounds.min) / (bounds.max - bounds.min)) * 100)) : 0);
  const errId = $derived(`err-${expr.id}`);
  // Error span in UTF-16 offsets [start, end); an empty span underlines the character before it.
  const span = $derived.by(() => {
    if (!err || locked) return null;
    const t = expr.text;
    let s = Math.max(0, Math.min(t.length, err.start));
    let e = Math.max(s, Math.min(t.length, err.end));
    if (e === s) {
      if (s > 0) s -= 1;
      else e = Math.min(t.length, 1);
    }
    return { pre: t.slice(0, s), mid: t.slice(s, e), post: t.slice(e) };
  });

  function onkeydown(e: KeyboardEvent) {
    const el = e.currentTarget as HTMLInputElement;
    if (e.key === 'Enter') {
      e.preventDefault();
      ops.enter(expr.id);
    } else if (e.key === 'ArrowUp' && e.altKey) {
      e.preventDefault();
      ops.reorder(expr.id, -1);
    } else if (e.key === 'ArrowDown' && e.altKey) {
      e.preventDefault();
      ops.reorder(expr.id, 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      ops.move(expr.id, -1);
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      ops.move(expr.id, 1);
    } else if ((e.key === 'Delete' || e.key === 'Backspace') && el.value === '' && !expr.table) {
      e.preventDefault();
      ops.remove(expr.id);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      ops.escape();
    } else if (e.key === 'Tab' && !e.shiftKey && err?.fix) {
      e.preventDefault();
      const f = err.fix;
      const t = expr.text;
      const next = t.slice(0, f.start) + f.replacement + t.slice(f.end);
      ops.text(expr.id, next);
      const caret = f.start + f.replacement.length;
      requestAnimationFrame(() => input?.setSelectionRange(caret, caret));
    }
  }

  function onSliderKey(e: KeyboardEvent) {
    if (!bounds) return;
    if (e.key === ' ') {
      e.preventDefault();
      ops.play(expr.id, value);
    } else if (e.shiftKey && ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(e.key)) {
      e.preventDefault();
      const dir = e.key === 'ArrowLeft' || e.key === 'ArrowDown' ? -1 : 1;
      const v = Math.max(bounds.min, Math.min(bounds.max, value + dir * 10 * bounds.step));
      setValue(Number(v.toFixed(10)), true);
    }
  }

  function setBound(key: keyof SliderBounds, raw: string) {
    if (!bounds) return;
    const n = Number(raw.trim());
    if (raw.trim() === '' || !Number.isFinite(n)) return;
    const b = { ...bounds, [key]: n };
    if (b.min >= b.max || b.step <= 0) return;
    ops.bounds(expr.id, b);
  }

  const menu = $derived.by((): MenuItem[] => {
    const items: MenuItem[] = [];
    if (!readonly) items.push({ label: 'Duplicate', run: () => ops.duplicate(expr.id) });
    if (!isSlider && !readonly)
      for (const s of ['solid', 'dashed', 'dotted'] as const)
        items.push({ label: s[0]!.toUpperCase() + s.slice(1), group: 'Line style', checked: (expr.line_style ?? 'solid') === s, run: () => ops.style(expr.id, s) });
    if (isSlider)
      for (const s of [0.5, 1, 2])
        items.push({ label: `${s}x`, group: 'Speed', checked: speed === s, run: () => ops.speed(expr.id, s) });
    if (!isSlider) items.push({ label: hidden ? 'Show' : 'Hide', run: () => ops.toggleHidden(expr.id) });
    if (!readonly) items.push({ label: 'Delete', danger: true, run: () => ops.remove(expr.id) });
    return items;
  });
</script>

<li
  class="row group relative grid grid-cols-[44px_1fr_28px] border-b border-line py-2 pr-2 {active ? 'bg-surface-2' : ''}"
  data-testid="expr-row"
  data-id={expr.id}
  data-kind={result?.kind ?? ''}
  data-locked={locked ? 'true' : undefined}
>
  <div class="flex justify-center pt-[3px]">
    <button
      type="button"
      class="swatch num grid h-[22px] w-[22px] place-items-center rounded-full text-[10.5px] font-semibold"
      style="--sw: {swatchColor}"
      data-hollow={hidden || err ? 'true' : undefined}
      aria-pressed={!hidden}
      aria-label="{hidden ? 'Show' : 'Hide'} curve {index}"
      title="{hidden ? 'Show' : 'Hide'} curve {index}"
      onclick={() => ops.toggleHidden(expr.id)}
      onkeydown={(e) => {
        if (e.key === ' ') {
          e.preventDefault();
          ops.toggleHidden(expr.id);
        }
      }}>{index}</button
    >
  </div>

  <div class="min-w-0">
    {#if expr.table}
      <p class="text-xs font-semibold text-ink-2">Table <span class="num">{expr.table.columns.map((c) => c.name).join(', ')}</span></p>
      <TableEditor table={expr.table} {index} {readonly} onchange={(t) => ops.table(expr.id, t)} />
      {#each fits as f (f.result.id)}
        {#if f.result.regression}<RegressionCard model={f.model} reg={f.result.regression} table={expr.table} />{/if}
      {/each}
    {:else if readonly}
      <p class="expr num break-words py-px {locked ? 'text-ink-2' : ''}" data-testid="expr-text">{expr.text}</p>
    {:else}
      <div class="relative">
        {#if span}
          <div class="mirror expr num pointer-events-none absolute inset-0 overflow-hidden whitespace-pre" aria-hidden="true">
            <span style="margin-left: {-scrollLeft}px">{span.pre}<span class="squiggle">{span.mid}</span>{span.post}</span>
          </div>
        {/if}
        <input
          bind:this={input}
          id="expr-input-{expr.id}"
          class="expr num relative w-full bg-transparent outline-none placeholder:text-ink-3"
          value={expr.text}
          placeholder="Type math, e.g. y = sin(x)"
          spellcheck="false"
          autocomplete="off"
          autocapitalize="off"
          aria-label="Expression {index}"
          aria-invalid={err && !locked ? 'true' : undefined}
          aria-describedby={err ? errId : undefined}
          oninput={(e) => ops.text(expr.id, e.currentTarget.value)}
          onscroll={(e) => (scrollLeft = e.currentTarget.scrollLeft)}
          onkeyup={(e) => (scrollLeft = e.currentTarget.scrollLeft)}
          onfocus={() => ops.focus(expr.id)}
          {onkeydown}
        />
      </div>
    {/if}

    {#if showPreview && result}<Latex latex={result.latex} class="mt-0.5" />{/if}
    {#if !expr.table && result?.regression && !result.regression.source_table_id}
      <RegressionCard model={expr.text} reg={result.regression} />
    {/if}

    {#if err && locked}
      <p id={errId} class="locked mt-1 flex items-start gap-1.5 rounded-sm px-2 py-1 text-xs leading-[18px] text-ink-2" data-testid="locked-note">
        <svg class="mt-px shrink-0" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><rect x="2" y="5.5" width="8" height="5.5" rx="1.2" fill="none" stroke="currentColor" stroke-width="1.3" /><path d="M4 5.5V4a2 2 0 0 1 4 0v1.5" fill="none" stroke="currentColor" stroke-width="1.3" /></svg>
        <span class="min-w-0">{err.message}</span>
      </p>
    {:else if err}
      <div id={errId} class="mt-1 text-xs">
        <p role="alert" class="text-danger-ink">{err.message}</p>
        {#if err.hint}<p class="mt-0.5 text-ink-2">Hint: {err.hint.replace(/^Hint:\s*/i, '')}</p>{/if}
        {#if err.code === 'undefined_variable' && err.variable && !readonly}
          <button type="button" class="mt-1.5 inline-flex h-6 items-center rounded-sm border border-line-strong bg-surface px-2 font-semibold text-accent-ink hover:bg-surface-2" onclick={() => ops.addSlider(err.variable ?? 'k', expr.id)}>
            Add slider for {err.variable}
          </button>
        {/if}
      </div>
    {/if}

    {#if isSlider && bounds && result?.slider}
      {@const name = result.slider.name}
      <div class="mt-2 flex items-center gap-2.5">
        <span class="num w-8 shrink-0 text-right text-xs text-ink-2">{fmtStep(bounds.min, bounds.step)}</span>
        <input
          type="range"
          class="track min-w-0 flex-1"
          style="--pct: {pct}%"
          min={bounds.min}
          max={bounds.max}
          step={bounds.step}
          {value}
          aria-label="Slider {name}"
          aria-valuetext="{name} = {fmtStep(value, bounds.step)}"
          oninput={(e) => setValue(Number(e.currentTarget.value), false)}
          onchange={(e) => setValue(Number(e.currentTarget.value), true)}
          onkeydown={onSliderKey}
        />
        <span class="num w-8 shrink-0 text-xs text-ink-2">{fmtStep(bounds.max, bounds.step)}</span>
        <button
          type="button"
          class="play grid h-6 w-6 shrink-0 place-items-center rounded-full border border-line-strong bg-surface text-ink hover:bg-surface-2"
          aria-label="{playing ? 'Pause' : 'Play'} {name}"
          aria-pressed={playing}
          onclick={() => ops.play(expr.id, value)}
        >
          {#if playing}
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M2.5 1.5v7M7.5 1.5v7" stroke="currentColor" stroke-width="2" stroke-linecap="round" /></svg>
          {:else}
            <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M3 1.5 8.5 5 3 8.5z" fill="currentColor" /></svg>
          {/if}
        </button>
      </div>
      {#if !readonly}
        <div class="mt-2 flex flex-wrap gap-1.5">
          {#each [['min', bounds.min], ['step', bounds.step], ['max', bounds.max]] as const as [k, v] (k)}
            <label class="chip num">
              <span class="text-ink-3">{k}</span>
              <input
                class="bg-transparent text-ink outline-none"
                style="width: {Math.max(1, String(v).length) + 0.5}ch"
                value={String(v)}
                aria-label="Slider {name} {k}"
                onchange={(e) => setBound(k, e.currentTarget.value)}
                onkeydown={(e) => {
                  if (e.key === 'Enter') e.currentTarget.blur();
                }}
              />
            </label>
          {/each}
        </div>
      {/if}
    {/if}
  </div>

  <div class="pt-px">
    {#if menu.length > 0}<RowMenu label="Row {index} options" items={menu} />{/if}
  </div>
</li>

<style>
  .row:focus-within {
    box-shadow: inset 2px 0 0 var(--u-accent);
  }
  .expr {
    font-size: 14px;
    line-height: 24px;
    letter-spacing: -0.02em;
    color: var(--u-ink);
    caret-color: var(--u-accent);
  }
  input.expr:focus-visible {
    outline: none;
  }
  .locked {
    background: var(--u-surface-2);
  }
  .mirror {
    color: transparent;
  }
  .squiggle {
    text-decoration: underline wavy var(--u-danger);
    text-decoration-thickness: 1.5px;
    text-underline-offset: 4px;
  }
  /* nudged toward ink so the row number keeps >= 4.5:1 on every palette slot in both themes */
  .swatch {
    background: color-mix(in srgb, var(--sw) 80%, var(--u-ink));
    color: var(--u-ink-inverse);
    border: 2px solid color-mix(in srgb, var(--sw) 80%, var(--u-ink));
  }
  .swatch[data-hollow] {
    background: transparent;
    color: var(--u-ink-2);
    border-color: var(--u-line-strong);
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 22px;
    padding: 0 3px 0 6px;
    border: 1px solid var(--u-line-strong);
    border-radius: 4px;
    background: var(--u-surface);
    font-size: 12px;
  }
  .chip:focus-within {
    outline: 2px solid var(--u-focus);
    outline-offset: 1px;
  }
  .track {
    appearance: none;
    height: 14px;
    background: transparent;
    cursor: pointer;
  }
  .track::-webkit-slider-runnable-track {
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(90deg, var(--u-accent) var(--pct), var(--u-surface-3) var(--pct));
  }
  .track::-moz-range-track {
    height: 4px;
    border-radius: 2px;
    background: linear-gradient(90deg, var(--u-accent) var(--pct), var(--u-surface-3) var(--pct));
  }
  .track::-webkit-slider-thumb {
    appearance: none;
    width: 14px;
    height: 14px;
    margin-top: -5px;
    border-radius: 50%;
    background: var(--u-surface);
    border: 2px solid var(--u-accent);
  }
  .track::-moz-range-thumb {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--u-surface);
    border: 2px solid var(--u-accent);
  }
  .track:focus-visible {
    outline: 2px solid var(--u-focus);
    outline-offset: 3px;
    border-radius: 4px;
  }
</style>
