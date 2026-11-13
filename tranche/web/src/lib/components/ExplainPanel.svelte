<script lang="ts">
  /** Explain panel (components.md Signature C, flows F13). */
  import { tick } from 'svelte';
  import Sigma from '@lucide/svelte/icons/sigma';
  import X from '@lucide/svelte/icons/x';
  import Copy from '@lucide/svelte/icons/copy';
  import Info from '@lucide/svelte/icons/info';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Braces from '@lucide/svelte/icons/braces';
  import IconButton from './IconButton.svelte';
  import Button from './Button.svelte';
  import Skeleton from './Skeleton.svelte';
  import { explain } from '../stores/explain.svelte';
  import { toasts } from '../stores/ui.svelte';
  import { fmtCarried, fmtDecimal, fmtMoney, fmtPct, fmtPrice, fmtShares } from '../format';
  import { Rational } from '../engine/rational';
  import type { ExplainInput, ExplainStep, ExplainTrace } from '../engine/types';
  import { problemText } from '../api/copy';

  let titleEl: HTMLHeadingElement | undefined = $state();
  const trace = $derived(explain.trace);

  $effect(() => {
    void explain.pulse;
    if (explain.isOpen) void tick().then(() => titleEl?.focus());
  });

  function fmtValue(value: string, unit: string): string {
    if (value === '') return '—';
    try {
      switch (unit) {
        case 'shares':
          return Rational.from(value).isInteger() ? fmtShares(value) : fmtDecimal(value, 4);
        case 'money':
          return fmtMoney(value, { dp: 2 });
        case 'price':
          return fmtPrice(value);
        case 'ratio':
          return fmtPct(value, 4);
        default:
          return value;
      }
    } catch {
      return value;
    }
  }
  function unitNote(t: ExplainTrace): string {
    switch (t.result.unit) {
      case 'price':
        return 'per share · 4 dp';
      case 'ratio':
        return 'of fully diluted · 4 dp';
      case 'money':
        return 'to the cent';
      default:
        return 'shares';
    }
  }
  function carried(t: ExplainTrace): string | null {
    if (t.result.unit !== 'price' && t.result.unit !== 'ratio') return null;
    try {
      return fmtCarried(t.result.value);
    } catch {
      return null;
    }
  }
  function inputValue(i: ExplainInput): string {
    if (/^\d+$/.test(i.value)) return fmtShares(i.value);
    if (/^-?\d+\.\d{2}$/.test(i.value) && Rational.from(i.value).abs().ge(100)) return fmtMoney(i.value, { dp: 2 });
    return i.value;
  }

  /** Steps in the full derivation that use this step's result. */
  const feedsInto = $derived.by(() => {
    if (!trace) return [] as ExplainStep[];
    const pool = (trace as ExplainTrace & { __pool?: ExplainStep[] }).__pool ?? [];
    const targetId = trace.steps[trace.steps.length - 1]?.id;
    if (!targetId) return [];
    return pool.filter((s) => s.inputs.some((i) => i.stepRef === targetId)).slice(0, 4);
  });

  function asText(t: ExplainTrace): string {
    const lines = [`${t.title}`, t.context, '', `Result: ${fmtValue(t.result.value, t.result.unit)} (${t.result.value})`, `Formula: ${t.formula}`, ''];
    t.steps.forEach((s, i) => lines.push(`${i + 1}. ${s.label}: ${s.substituted} = ${fmtValue(s.value, s.unit)}`));
    if (t.conventions.length) lines.push('', ...t.conventions.map((c) => `- ${c}`));
    lines.push('', 'Modeling tool — not legal, tax or investment advice.');
    return lines.join('\n');
  }
  async function copy(kind: 'text' | 'json') {
    if (!trace) return;
    const body = kind === 'text' ? asText(trace) : JSON.stringify(trace, null, 2);
    try {
      await navigator.clipboard.writeText(body);
      toasts.success('Copied explanation.');
    } catch {
      toasts.error('Couldn’t copy to the clipboard. Select the text and copy it manually.');
    }
  }
  function focusSource(i: ExplainInput) {
    if (i.stepRef && explain.drill(i.stepRef)) return;
    const f = i.source?.field;
    if (!f) return;
    const el = document.querySelector<HTMLElement>(`[data-trace-field="${f}"]`);
    const target = el?.matches('input,[role="slider"],button') ? el : (el?.querySelector<HTMLElement>('input,[role="slider"]') ?? null);
    target?.focus();
  }
  function pulseSource(i: ExplainInput, on: boolean) {
    const f = i.source?.field;
    if (!f) return;
    document.querySelectorAll<HTMLElement>(`[data-trace-field="${f}"]`).forEach((el) => el.classList.toggle('source-pulse', on));
  }
</script>

<aside
  id="explain-panel"
  aria-label={trace ? `Explain: ${trace.title}` : 'Explain'}
  class="explain flex min-h-0 flex-col border-l border-border bg-surface-raised"
>
  <div class="flex items-center gap-2 px-4 pt-3.5">
    <Sigma size={16} strokeWidth={1.6} class="text-trace" aria-hidden="true" />
    <span class="caps-label !text-trace">Explain</span>
    <span class="ml-auto"></span>
    <IconButton label="Close explanation" icon={X} size="sm" onclick={() => explain.close()} />
  </div>

  {#if explain.stack.length > 0}
    <button type="button" class="mx-4 mt-1 inline-flex w-max items-center gap-1 text-xs font-medium text-text-muted hover:text-text" onclick={() => explain.back()}>
      <ArrowLeft size={12} strokeWidth={1.6} aria-hidden="true" />Back
    </button>
  {/if}

  <div class="min-h-0 flex-1 overflow-y-auto pb-4">
    {#if explain.loading && !trace}
      <div class="space-y-3 px-4 pt-3" aria-busy="true">
        <Skeleton w="70%" h="18px" />
        <Skeleton w="45%" h="34px" />
        <Skeleton h="54px" />
        <Skeleton h="44px" />
        <Skeleton h="44px" />
        <p class="vh" role="status">Loading explanation…</p>
      </div>
    {:else if explain.error}
      <div class="px-4 pt-4" role="alert">
        <p class="text-sm">Couldn’t load the explanation. {problemText(explain.error)}</p>
        <div class="mt-3"><Button size="sm" variant="primary" onclick={() => explain.retry()}>Retry</Button></div>
      </div>
    {:else if !trace}
      <div class="px-4 pt-6 text-sm text-text-muted">
        <p>Select any computed number to see how it was worked out.</p>
        <p class="mt-3 inline-flex items-center gap-2 text-xs">
          <span class="num rounded-xs border-b border-dotted border-border-strong px-1">1,250,000</span> →
          <span class="explainable is-traced num">1,250,000</span>
        </p>
      </div>
    {:else}
      {#if trace.stale}
        <p class="banner banner-warn mx-4 mt-2 text-xs" role="status">The ledger changed since this number was computed. Showing it recomputed on current data.</p>
      {/if}
      <h2 bind:this={titleEl} tabindex="-1" class="px-4 pt-1 text-base leading-[22px] font-semibold outline-none">{trace.title}</h2>
      {#if trace.context}<p class="px-4 text-xs text-text-muted">{trace.context}</p>{/if}
      <div class="flex flex-wrap items-baseline gap-x-2.5 px-4 pt-1.5 pb-1">
        <span class="num text-[34px] leading-10 font-medium tracking-[-0.04em]">{fmtValue(trace.result.value, trace.result.unit)}</span>
        <span class="num text-xs text-text-muted">{unitNote(trace)}</span>
      </div>
      {#if carried(trace)}<p class="num px-4 text-xs text-text-muted">carried {carried(trace)}</p>{/if}

      {#if trace.formula}
        <div class="num mx-4 mt-2 rounded-sm border border-border bg-surface-sunken px-3 py-2 text-xs leading-[18px] text-text">{trace.formula}</div>
      {/if}

      <ol class="mt-3 px-4">
        {#each trace.steps as s, i (s.id)}
          {@const last = i === trace.steps.length - 1}
          <li class="step grid grid-cols-[22px_1fr] gap-x-2 border-t border-border py-2 {last ? 'final' : ''}">
            <span class="num box grid h-[18px] w-5 place-items-center rounded-[3px] border border-border-strong text-2xs text-text-muted">{i + 1}</span>
            <div class="min-w-0">
              <p class="text-xs leading-[18px] text-text">{s.label}</p>
              <p class="num mt-px text-2xs leading-4 break-words text-text-muted">{s.substituted}</p>
              {#if s.inputs.some((x) => x.source?.field || x.stepRef)}
                <p class="mt-1 flex flex-wrap gap-1">
                  {#each s.inputs.filter((x) => x.source?.field || x.stepRef) as inp (inp.name)}
                    <button
                      type="button"
                      class="chip num rounded-xs px-1 text-2xs"
                      title={inp.stepRef ? `Show how ${inp.name} was worked out` : `Go to ${inp.source?.label ?? inp.name}`}
                      onclick={() => focusSource(inp)}
                      onmouseenter={() => pulseSource(inp, true)}
                      onmouseleave={() => pulseSource(inp, false)}
                      onfocus={() => pulseSource(inp, true)}
                      onblur={() => pulseSource(inp, false)}>{inp.name} {inputValue(inp)}</button
                    >
                  {/each}
                </p>
              {/if}
            </div>
            <p class="num col-start-2 mt-1 flex justify-end gap-2 text-xs text-text-muted">
              <span>=</span><b class="result font-medium text-text">{fmtValue(s.value, s.unit)}</b>
            </p>
          </li>
        {/each}
      </ol>

      {#if feedsInto.length}
        <div class="mt-3 px-4">
          <p class="caps-label mb-1">Feeds into</p>
          {#each feedsInto as f (f.id)}
            <button type="button" class="-mx-2 flex w-[calc(100%+1rem)] justify-between gap-2 rounded-sm px-2 py-1.5 text-left text-xs hover:bg-surface-hover" onclick={() => explain.drill(f.id)}>
              <span class="border-b border-dotted border-border-strong">{f.label}</span>
              <b class="num text-xs font-medium text-text-muted">{fmtValue(f.value, f.unit)}</b>
            </button>
          {/each}
        </div>
      {/if}

      {#if trace.inputs.some((i) => i.source && !i.stepRef)}
        <div class="mt-3 px-4">
          <p class="caps-label mb-1">Inputs</p>
          <dl class="text-xs">
            {#each trace.inputs.filter((i) => i.source && !i.stepRef) as i (i.name)}
              <div class="flex justify-between gap-2 py-1">
                <dt class="text-text-muted">{i.name}<span class="block text-2xs text-text-muted">{i.source?.label}</span></dt>
                <dd class="num">{inputValue(i)}</dd>
              </div>
            {/each}
          </dl>
        </div>
      {/if}

      {#if trace.conventions.length}
        <div class="mt-3 flex gap-2 px-4 text-2xs leading-4 text-text-muted">
          <Info size={14} strokeWidth={1.6} class="mt-px shrink-0" aria-hidden="true" />
          <ul class="space-y-1">
            {#each trace.conventions as c (c)}<li>{c}</li>{/each}
          </ul>
        </div>
      {/if}
    {/if}
  </div>

  {#if trace}
    <div class="flex items-center gap-2 border-t border-border px-4 py-3">
      <Button size="sm" icon={Copy} onclick={() => copy('text')}>Copy as text</Button>
      <Button size="sm" variant="ghost" icon={Braces} onclick={() => copy('json')}>JSON</Button>
      <span class="num ml-auto text-right text-2xs leading-[14px] text-text-muted">
        engine {explain.meta.engine ?? 'client'}{#if explain.meta.computeMs !== undefined}<br />computed in {explain.meta.computeMs} ms{/if}
      </span>
    </div>
  {/if}
</aside>

<style>
  .explain {
    box-shadow: -8px 0 24px -20px color-mix(in oklab, var(--color-black) 30%, transparent);
  }
  .chip {
    background: var(--color-trace-soft);
    color: var(--color-trace);
    box-shadow: inset 0 -1px 0 var(--color-trace-line);
  }
  .chip:hover {
    filter: brightness(0.97);
  }
  .step.final {
    background: linear-gradient(90deg, var(--color-trace-soft), transparent);
    margin: 0 -16px;
    padding-left: 16px;
    padding-right: 16px;
    border-top: 1.5px solid var(--color-trace-line);
  }
  .step.final .box {
    background: var(--color-trace);
    color: var(--color-surface-raised);
    border-color: var(--color-trace);
  }
  .step.final .result {
    color: var(--color-trace);
    font-size: 14px;
  }
</style>
