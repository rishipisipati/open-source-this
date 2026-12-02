<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import type { Condition, ConditionField, ConditionOp } from '../../api/client';
  import Icon from '../../components/Icon.svelte';
  import type { CondStatus } from '../../rules/diff';
  import { FIELDS, FIELD_ORDER, OP_SYMBOL, defaultValue, formatValue, fromInput, opsFor, suffix, toInput } from '../../rules/fields';

  interface Props {
    cond: Condition;
    index: number;
    ruleName: string;
    status: CondStatus;
    oncheckpoint: () => void;
    onremove: () => void;
    oninvalid: (invalid: boolean) => void;
    ondragstart: (e: DragEvent) => void;
    ondrop: (e: DragEvent) => void;
  }
  let { cond = $bindable(), index, ruleName, status, oncheckpoint, onremove, oninvalid, ondragstart, ondrop }: Props = $props();

  let text = $state('');
  let invalid = $state(false);
  let dragOver = $state(false);
  const changed = $derived(status.kind !== 'same');
  const unit = $derived(suffix(cond.field));

  // Keep the text box in sync when the value changes from outside (undo, restore, field change).
  $effect(() => {
    const v = cond.value;
    const f = cond.field;
    if (typeof v === 'boolean') return;
    untrack(() => {
      if (fromInput(f, text) !== v) {
        text = toInput(f, v);
        setInvalid(false);
      }
    });
  });

  onDestroy(() => {
    if (invalid) oninvalid(false);
  });

  function setInvalid(v: boolean) {
    if (invalid !== v) {
      invalid = v;
      oninvalid(v);
    }
  }
  function onText(raw: string) {
    text = raw;
    const parsed = fromInput(cond.field, raw);
    if (parsed === null) setInvalid(true);
    else {
      setInvalid(false);
      cond.value = parsed;
    }
  }
  function onField(e: Event) {
    oncheckpoint();
    const f = (e.currentTarget as HTMLSelectElement).value as ConditionField;
    cond.field = f;
    if (!opsFor(f).includes(cond.op)) cond.op = 'eq';
    cond.value = defaultValue(f);
    text = typeof cond.value === 'boolean' ? '' : toInput(f, cond.value);
    setInvalid(false);
  }
  function onOp(e: Event) {
    oncheckpoint();
    cond.op = (e.currentTarget as HTMLSelectElement).value as ConditionOp;
  }
  const wasText = $derived(
    status.kind === 'changed'
      ? `${status.was.op !== cond.op ? OP_SYMBOL[status.was.op] + ' ' : ''}${formatValue(status.was.field, status.was.value)}`
      : null,
  );
</script>

<div
  role="group"
  aria-label="{ruleName}, condition {index + 1}"
  data-cond-index={index}
  class="grid h-9 grid-cols-[1.25rem_1.25rem_minmax(7.5rem,11rem)_3.5rem_8.5rem_1fr_1.75rem] items-center gap-2 rounded-md border pr-1.5 pl-1 text-sm
    {changed ? 'border-warn bg-warn-subtle' : 'border-border bg-surface-sunken'} {dragOver ? 'ring-2 ring-accent' : ''}"
  ondragover={(e) => {
    e.preventDefault();
    dragOver = true;
  }}
  ondragleave={() => (dragOver = false)}
  ondrop={(e) => {
    dragOver = false;
    ondrop(e);
  }}
>
  <span
    draggable="true"
    role="presentation"
    data-testid="cond-grip"
    class="grid h-full cursor-grab place-items-center text-fg-muted hover:text-fg"
    title="Drag to reorder, or Alt+Up/Down"
    {ondragstart}><Icon name="grip" size={14} /></span
  >
  <span class="num text-center text-xs text-fg-muted">{index + 1}</span>
  <select class="h-7 min-w-0 cursor-pointer appearance-none rounded-sm bg-transparent px-1 font-[550] text-fg hover:bg-surface" title="Change field" aria-label="Field" value={cond.field} onchange={onField}>
    {#each FIELD_ORDER as f (f)}<option value={f}>{FIELDS[f].label}</option>{/each}
  </select>
  <select class="num h-7 cursor-pointer appearance-none rounded-sm border border-border bg-surface text-center text-fg [text-align-last:center]" title="Change operator" aria-label="Operator" value={cond.op} onchange={onOp}>
    {#each opsFor(cond.field) as o (o)}<option value={o}>{OP_SYMBOL[o]}</option>{/each}
  </select>
  {#if typeof cond.value === 'boolean'}
    <select
      class="num h-7 rounded-sm border bg-surface px-2 text-fg {changed ? 'border-warn' : 'border-border-strong'}"
      aria-label="Value"
      value={cond.value ? 'true' : 'false'}
      onchange={(e) => {
        oncheckpoint();
        cond.value = (e.currentTarget as HTMLSelectElement).value === 'true';
      }}
    >
      <option value="true">Product's</option>
      <option value="false">Other</option>
    </select>
  {:else}
    <div class="relative">
      <input
        class="num h-7 w-full rounded-sm border bg-surface px-2 text-fg {unit === '$' ? 'pl-5' : ''} {unit && unit !== '$' ? 'pr-5' : ''}
          {invalid ? 'border-danger' : changed ? 'border-warn' : 'border-border-strong'} focus:border-accent focus:outline-none"
        aria-label="Value"
        aria-invalid={invalid ? 'true' : undefined}
        inputmode="decimal"
        value={text}
        onfocus={oncheckpoint}
        oninput={(e) => onText(e.currentTarget.value)}
      />
      {#if unit}<span class="pointer-events-none absolute top-1/2 -translate-y-1/2 text-xs text-fg-muted {unit === '$' ? 'left-2' : 'right-2'}">{unit}</span>{/if}
    </div>
  {/if}
  <span class="truncate text-xs text-warn-fg">
    {#if invalid}<span class="text-danger-fg">Enter a number</span>
    {:else if wasText}was <s class="num">{wasText}</s>
    {:else if status.kind === 'new'}new{/if}
  </span>
  <button type="button" class="grid size-7 place-items-center rounded-sm text-fg-muted hover:bg-surface hover:text-danger-fg" aria-label="Remove condition {index + 1}" onclick={onremove}>
    <Icon name="x" size={14} />
  </button>
</div>
