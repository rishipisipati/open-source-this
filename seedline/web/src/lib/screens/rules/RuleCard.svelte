<script lang="ts">
  import type { Rule, RuleAction } from '../../api/client';
  import Icon from '../../components/Icon.svelte';
  import Kbd from '../../components/Kbd.svelte';
  import Pill from '../../components/Pill.svelte';
  import VerdictPill from '../../components/VerdictPill.svelte';
  import ConditionRow from './ConditionRow.svelte';
  import { diffRule } from '../../rules/diff';
  import { ACTION_LABEL, conditionText } from '../../rules/fields';
  import { count } from '../../format';

  interface Props {
    rule: Rule;
    index: number;
    total: number;
    live: Rule | undefined;
    matched: number | null;
    reached: number | null;
    expanded: boolean;
    lifted: boolean;
    nameEl?: HTMLInputElement | null;
    onexpand: () => void;
    oncheckpoint: () => void;
    onmove: (delta: number) => void;
    onlift: () => void;
    onremove: () => void;
    onaddcondition: () => void;
    onmovecondition: (from: number, to: number) => void;
    onremovecondition: (i: number) => void;
    oninvalid: (key: string, invalid: boolean) => void;
    ondragrule: (e: DragEvent) => void;
    ondroprule: (e: DragEvent) => void;
  }
  let {
    rule = $bindable(),
    index,
    total,
    live,
    matched,
    reached,
    expanded,
    lifted,
    nameEl = $bindable(),
    onexpand,
    oncheckpoint,
    onmove,
    onlift,
    onremove,
    onaddcondition,
    onmovecondition,
    onremovecondition,
    oninvalid,
    ondragrule,
    ondroprule,
  }: Props = $props();

  const diff = $derived(diffRule(rule, live));
  const edited = $derived(!diff.isNew && diff.changes > 0);
  let dragCond = -1;
  let dropOver = $state(false);

  function gripKey(e: KeyboardEvent) {
    if (e.key === ' ' || e.key === 'Enter') {
      e.preventDefault();
      onlift();
    } else if (lifted && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault();
      onmove(e.key === 'ArrowUp' ? -1 : 1);
    } else if (lifted && e.key === 'Escape') {
      e.preventDefault();
      onlift();
    }
  }
</script>

<li
  class="relative flex overflow-hidden rounded-md border bg-surface transition-colors
    {expanded ? 'border-accent shadow-[0_0_0_1px_var(--color-accent)]' : 'border-border hover:border-border-strong'}
    {dropOver ? 'ring-2 ring-accent' : ''} {lifted ? 'shadow-md' : ''}"
  data-rule-id={rule.id}
  ondragover={(e) => {
    if (e.dataTransfer?.types.includes('application/x-seedline-rule')) {
      e.preventDefault();
      dropOver = true;
    }
  }}
  ondragleave={() => (dropOver = false)}
  ondrop={(e) => {
    dropOver = false;
    ondroprule(e);
  }}
  onfocusin={() => {
    if (!expanded) onexpand();
  }}
>
  <div
    class="flex w-11 shrink-0 cursor-grab flex-col items-center gap-2 border-r border-border bg-surface-sunken pt-3"
    draggable="true"
    role="presentation"
    data-testid="rule-grip"
    ondragstart={ondragrule}
  >
    <button
      type="button"
      class="grid size-7 place-items-center rounded-sm text-fg-muted hover:text-fg {lifted ? 'bg-accent-subtle text-accent-fg' : ''}"
      aria-label="Reorder rule {index + 1}, press space to lift"
      aria-pressed={lifted}
      onkeydown={gripKey}
      onclick={(e) => e.preventDefault()}
    >
      <Icon name="grip" />
    </button>
    <span class="num text-sm text-fg-muted" aria-hidden="true">{index + 1}</span>
  </div>

  <div class="min-w-0 flex-1 px-4 py-3">
    <div class="flex items-center gap-2">
      {#if expanded}
        <label class="sr-only" for="rule-name-{rule.id}">Rule {index + 1} name</label>
        <input
          id="rule-name-{rule.id}"
          bind:this={nameEl}
          class="h-7 min-w-24 max-w-[22rem] [field-sizing:content] rounded-sm border border-transparent bg-transparent px-1 -ml-1 text-base font-[550] hover:border-border focus:border-accent focus:outline-none
            {diff.nameChanged ? 'border-warn' : ''}"
          maxlength="80"
          bind:value={rule.name}
          onfocus={oncheckpoint}
          aria-invalid={rule.name.trim() === '' ? 'true' : undefined}
        />
      {:else}
        <button type="button" class="truncate text-left text-base font-[550]" onclick={onexpand}>{rule.name || 'Untitled rule'}</button>
      {/if}
      <VerdictPill action={rule.action} />
      {#if diff.isNew}<Pill tone="warn" dot={false}>New</Pill>{:else if edited}<Pill tone="warn" dot={false}>Edited</Pill>{/if}
      <span class="ml-auto shrink-0 text-sm text-fg-muted tabular-nums">
        {#if matched !== null && reached !== null}{count(matched)} of {count(reached)} matched{:else}<span class="text-fg-muted">… matched</span>{/if}
      </span>
    </div>

    {#if !expanded}
      {#if rule.conditions.length}
        <ul class="mt-2 flex flex-wrap gap-1.5" aria-label="Conditions of {rule.name}">
          {#each rule.conditions as c, ci (ci)}
            <li class="chip chip-plain {diff.conds[ci]?.kind !== 'same' ? 'chip-new' : ''}">{conditionText(c)}</li>
          {/each}
        </ul>
      {:else}
        <p class="mt-2 text-xs text-fg-muted">No conditions. Matches every request that reaches it.</p>
      {/if}
    {:else}
      <div class="mt-3 flex flex-col" role="group" aria-label="Conditions of {rule.name || `rule ${index + 1}`}">
        {#each rule.conditions as _, ci (ci)}
          {#if ci > 0}<span class="label py-1 pl-10" aria-hidden="true">AND</span>{/if}
          <ConditionRow
            bind:cond={rule.conditions[ci]!}
            index={ci}
            ruleName={rule.name}
            status={diff.conds[ci] ?? { kind: 'new' }}
            {oncheckpoint}
            onremove={() => onremovecondition(ci)}
            oninvalid={(v) => oninvalid(`${rule.id}:${ci}`, v)}
            ondragstart={(e) => {
              e.stopPropagation();
              dragCond = ci;
              e.dataTransfer?.setData('application/x-seedline-cond', String(ci));
              if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
            }}
            ondrop={(e) => {
              if (dragCond >= 0 && dragCond !== ci) {
                e.preventDefault();
                e.stopPropagation();
                onmovecondition(dragCond, ci);
              }
              dragCond = -1;
            }}
          />
        {/each}
        {#if diff.removed.length}
          <p class="mt-2 text-xs text-warn-fg">Removed: {#each diff.removed as r, ri (ri)}<s class="num">{conditionText(r)}</s>{ri < diff.removed.length - 1 ? ', ' : ''}{/each}</p>
        {/if}
        <div class="mt-3 flex items-center gap-3">
          <button type="button" class="flex h-7 items-center gap-1.5 text-sm font-[550] text-accent-fg hover:underline disabled:opacity-45" onclick={onaddcondition} disabled={rule.conditions.length >= 8}>
            <Icon name="plus" size={14} /> Add condition <Kbd keys="c" />
          </button>
          <button type="button" class="h-7 text-sm text-fg-muted hover:text-danger-fg" onclick={onremove}>Delete rule</button>
          <span class="ml-auto flex items-center gap-2 text-sm text-fg-muted">
            <label for="rule-action-{rule.id}">Then</label>
            <select
              id="rule-action-{rule.id}"
              class="h-7 rounded-sm border px-2 text-sm font-[550] {diff.actionChanged ? 'border-warn' : 'border-border-strong'} bg-surface text-fg"
              value={rule.action}
              onchange={(e) => {
                oncheckpoint();
                rule.action = (e.currentTarget as HTMLSelectElement).value as RuleAction;
              }}
            >
              {#each Object.entries(ACTION_LABEL) as [v, l] (v)}<option value={v}>{l}</option>{/each}
            </select>
          </span>
        </div>
      </div>
    {/if}
  </div>
  {#if total > 1 && expanded}
    <span class="sr-only">Rule {index + 1} of {total}. Alt plus arrow keys reorder.</span>
  {/if}
</li>
