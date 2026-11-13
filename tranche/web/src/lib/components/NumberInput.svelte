<script lang="ts">
  /**
   * Number / money / share / percent input (components.md "Inputs", flows F0.2).
   * type="text" + inputmode; accepts shorthand ("24m", "$1.5M", "2.4e7"); exact decimal strings
   * out (no float round-trip); ghost line shows the parsed value; ↑/↓ step, Shift ×10.
   */
  import Field from './Field.svelte';
  import { Rational } from '../engine/rational';
  import {
    canonicalDecimal,
    currencySymbol,
    displayGrouped,
    displayMoneyInput,
    fmtMoney,
    fmtShares,
    parseMoney,
    parsePercent,
    parsePrice,
    parseShares,
    type ParseResult,
  } from '../format';

  export type NumKind = 'money' | 'shares' | 'price' | 'percent' | 'multiple' | 'months' | 'int';
  type Reason = Exclude<ParseResult, { ok: true }>['reason'];

  interface Props {
    id: string;
    label: string;
    kind: NumKind;
    value: string;
    parseError?: Reason | null;
    required?: boolean;
    hint?: string | null;
    error?: string | null;
    warning?: string | null;
    labelHidden?: boolean;
    placeholder?: string;
    suffix?: string;
    min?: string;
    max?: string;
    step?: string;
    size?: 'sm' | 'md';
    class?: string;
    disabled?: boolean;
    readonly?: boolean;
    traceField?: string;
    traced?: boolean;
    oninput?: (v: string) => void;
    onblur?: () => void;
    inputEl?: HTMLInputElement | null;
  }

  let {
    id,
    label,
    kind,
    value = $bindable(''),
    parseError = $bindable(null),
    required = false,
    hint = null,
    error = null,
    warning = null,
    labelHidden = false,
    placeholder,
    suffix,
    min,
    max,
    step,
    size = 'md',
    class: klass = '',
    disabled = false,
    readonly = false,
    traceField,
    traced = false,
    oninput,
    onblur,
    inputEl = $bindable(null),
  }: Props = $props();

  function display(v: string): string {
    if (v === '') return '';
    if (kind === 'money') return displayMoneyInput(v);
    if (kind === 'shares' || kind === 'int' || kind === 'months') return displayGrouped(v);
    return v;
  }

  let text = $state('');
  let focused = $state(false);
  // Keep the visible text in sync when the value changes from outside (slider, reset).
  $effect(() => {
    const v = value;
    if (!focused) text = display(v);
  });

  function parse(raw: string): ParseResult {
    switch (kind) {
      case 'money':
        return parseMoney(raw);
      case 'price':
        return parsePrice(raw);
      case 'percent':
        return parsePercent(raw);
      case 'multiple': {
        const r = parsePrice(raw.replace(/[x×]$/i, ''));
        return r;
      }
      default:
        return parseShares(raw);
    }
  }

  function commit(raw: string) {
    const r = parse(raw);
    if (r.ok) {
      parseError = null;
      if (r.value !== value) {
        value = r.value;
        oninput?.(r.value);
      }
    } else if (r.reason === 'empty') {
      parseError = null;
      if (value !== '') {
        value = '';
        oninput?.('');
      }
    } else {
      parseError = r.reason;
    }
  }

  const ghost = $derived.by(() => {
    if (!focused || text.trim() === '' || parseError) return null;
    if (kind === 'money' && /[kmb]|e/i.test(text) && value) return `= ${fmtMoney(value)}`;
    if ((kind === 'shares' || kind === 'int') && /[km]/i.test(text) && value) return `= ${fmtShares(value)}`;
    return null;
  });

  const stepSize = $derived(
    step ?? (kind === 'shares' ? '1000' : kind === 'money' ? '100000' : kind === 'percent' ? '0.25' : kind === 'price' ? '0.01' : kind === 'multiple' ? '0.1' : '1'),
  );

  function onkeydown(e: KeyboardEvent) {
    if (readonly || disabled) return;
    if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
    e.preventDefault();
    const cur = value === '' ? Rational.ZERO : Rational.from(value);
    const delta = Rational.from(stepSize).mul(e.shiftKey ? 10 : 1);
    let next = e.key === 'ArrowUp' ? cur.add(delta) : cur.sub(delta);
    if (next.lt(0)) next = Rational.ZERO;
    if (min !== undefined && next.lt(min)) next = Rational.from(min);
    if (max !== undefined && next.gt(max)) next = Rational.from(max);
    const dp = kind === 'money' ? 2 : kind === 'price' ? 6 : kind === 'percent' ? 4 : kind === 'multiple' ? 6 : 0;
    const clean = dp === 0 ? next.floor().toString() : canonicalDecimal(next, dp);
    value = clean;
    parseError = null;
    text = display(clean);
    oninput?.(clean);
  }

  const prefix = $derived(kind === 'money' || kind === 'price' ? currencySymbol().trim() : null);
  const suf = $derived(suffix ?? (kind === 'percent' ? '%' : kind === 'multiple' ? '×' : kind === 'months' ? 'months' : null));
  const inputmode = $derived(kind === 'shares' || kind === 'int' || kind === 'months' ? 'numeric' : 'decimal');
</script>

<Field {id} {label} {required} {hint} {error} {warning} {labelHidden} {ghost} class={klass}>
  {#snippet children({ describedBy, invalid })}
    <div
      class="input flex items-center gap-1.5 {size === 'sm' ? 'input-sm' : ''} {invalid ? 'invalid' : ''} {disabled || readonly ? 'bg-surface-sunken' : ''} {traced ? 'ring-1 ring-trace-line' : ''}"
      data-trace-field={traceField}
    >
      {#if prefix}<span class="num text-text-muted select-none" aria-hidden="true">{prefix}</span>{/if}
      <input
        bind:this={inputEl}
        {id}
        type="text"
        {inputmode}
        autocomplete="off"
        spellcheck="false"
        class="num h-full w-full min-w-0 bg-transparent text-right text-sm outline-none placeholder:text-text-muted {traced ? 'text-trace' : ''}"
        {placeholder}
        {disabled}
        {readonly}
        value={text}
        aria-invalid={invalid ? 'true' : undefined}
        aria-describedby={describedBy}
        aria-required={required ? 'true' : undefined}
        oninput={(e) => {
          text = e.currentTarget.value;
          commit(text);
        }}
        onfocus={() => (focused = true)}
        onblur={() => {
          focused = false;
          commit(text);
          if (!parseError) text = display(value);
          onblur?.();
        }}
        {onkeydown}
      />
      {#if suf}<span class="text-xs text-text-muted select-none" aria-hidden="true">{suf}</span>{/if}
    </div>
  {/snippet}
</Field>
