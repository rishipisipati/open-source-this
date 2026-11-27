<script lang="ts">
  // Rule builder shared by Segments and the Split step: attribute comparisons and event counts,
  // AND/OR with one nested group level. Evaluation is the API's job; this only edits the JSON.
  import type { AttributeCondition, Catalog, Condition, EventCountCondition, RuleGroup } from '../api/types';
  import Button from '../components/Button.svelte';
  import Segmented from '../components/Segmented.svelte';

  let {
    rules = $bindable(),
    catalog,
    errors = {},
    prefix = 'rules',
    onchange,
    disabled = false,
    idPrefix,
  }: {
    rules: RuleGroup;
    catalog: Catalog | null;
    errors?: Record<string, string[]>;
    prefix?: string;
    onchange?: () => void;
    disabled?: boolean;
    idPrefix: string;
  } = $props();

  type Group = { kind: 'group'; combinator: 'and' | 'or'; conditions: Condition[] };
  type Item = Condition | Group;

  const OPS: { value: AttributeCondition['operator']; label: string }[] = [
    { value: 'eq', label: 'is' }, { value: 'neq', label: 'is not' }, { value: 'gt', label: '>' }, { value: 'gte', label: '>=' },
    { value: 'lt', label: '<' }, { value: 'lte', label: '<=' }, { value: 'contains', label: 'contains' }, { value: 'in', label: 'is one of' },
    { value: 'exists', label: 'is set' }, { value: 'not_exists', label: 'is not set' },
  ];
  const EV_OPS: { value: EventCountCondition['operator']; label: string }[] = [
    { value: 'gte', label: 'at least' }, { value: 'lte', label: 'at most' }, { value: 'eq', label: 'exactly' },
  ];

  const attrs = $derived(catalog?.attributes ?? [{ key: 'plan', type: 'string' as const }]);
  const events = $derived(catalog?.events ?? ['session_start']);

  function changed() {
    rules = { ...rules };
    onchange?.();
  }
  function attrType(key: string): string {
    return attrs.find((a) => a.key === key)?.type ?? 'string';
  }
  function show(v: AttributeCondition['value']): string {
    if (v == null) return '';
    return Array.isArray(v) ? v.join(', ') : String(v);
  }
  function parse(c: AttributeCondition, raw: string): AttributeCondition['value'] {
    if (c.operator === 'exists' || c.operator === 'not_exists') return null;
    if (c.operator === 'in') return raw.split(',').map((s) => s.trim()).filter(Boolean);
    const t = attrType(c.attribute);
    if (t === 'number' && raw.trim() !== '' && !Number.isNaN(Number(raw))) return Number(raw);
    if (t === 'boolean' && (raw === 'true' || raw === 'false')) return raw === 'true';
    return raw;
  }
  function newAttr(): AttributeCondition {
    return { kind: 'attribute', attribute: attrs[0]?.key ?? 'plan', operator: 'eq', value: '' };
  }
  function newEvent(): EventCountCondition {
    return { kind: 'event_count', event: events[0] ?? 'session_start', operator: 'gte', count: 1, within_days: 7 };
  }
  function err(path: string): string | null {
    const keys = Object.keys(errors).filter((k) => k === path || k.startsWith(`${path}.`));
    return keys.length ? keys.flatMap((k) => errors[k] ?? []).join(' ') : null;
  }
</script>

{#snippet condition(c: Condition, list: Item[], i: number, path: string, label: string)}
  {@const e = err(path)}
  <li class="flex flex-col gap-1">
    <div class="flex flex-wrap items-center gap-1.5">
      <select
        class="u-input u-select w-36"
        aria-label="{label} type"
        {disabled}
        value={c.kind}
        onchange={(ev) => { list[i] = (ev.currentTarget as HTMLSelectElement).value === 'event_count' ? newEvent() : newAttr(); changed(); }}
      >
        <option value="attribute">Attribute</option>
        <option value="event_count">Event count</option>
      </select>
      {#if c.kind === 'attribute'}
        <select class="u-input u-select w-32" aria-label="{label} attribute" {disabled} bind:value={c.attribute} onchange={changed}>
          {#each attrs as a (a.key)}<option value={a.key}>{a.key}</option>{/each}
          {#if !attrs.some((a) => a.key === c.attribute)}<option value={c.attribute}>{c.attribute}</option>{/if}
        </select>
        <select class="u-input u-select w-28" aria-label="{label} operator" {disabled} bind:value={c.operator} onchange={() => { c.value = parse(c, show(c.value)); changed(); }}>
          {#each OPS as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
        </select>
        {#if c.operator !== 'exists' && c.operator !== 'not_exists'}
          <input
            class="u-input w-32 {e ? 'u-invalid' : ''}"
            aria-label="{label} value"
            aria-invalid={e ? 'true' : undefined}
            {disabled}
            value={show(c.value)}
            placeholder={c.operator === 'in' ? 'a, b, c' : 'value'}
            oninput={(ev) => { c.value = parse(c, (ev.currentTarget as HTMLInputElement).value); changed(); }}
          />
        {/if}
      {:else}
        <select class="u-input u-select w-32" aria-label="{label} event" {disabled} bind:value={c.event} onchange={changed}>
          {#each events as ev (ev)}<option value={ev}>{ev}</option>{/each}
        </select>
        <select class="u-input u-select w-24" aria-label="{label} comparison" {disabled} bind:value={c.operator} onchange={changed}>
          {#each EV_OPS as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
        </select>
        <input class="u-input num w-16 {e ? 'u-invalid' : ''}" type="number" min="0" aria-label="{label} count" {disabled} bind:value={c.count} oninput={changed} />
        <span class="text-ink-2">in last</span>
        <input class="u-input num w-16" type="number" min="1" max="30" aria-label="{label} days" {disabled} bind:value={c.within_days} oninput={changed} />
        <span class="text-ink-2">days</span>
      {/if}
      <Button variant="ghost" size="sm" {disabled} aria-label="Remove {label}" onclick={() => { list.splice(i, 1); changed(); }}>Remove</Button>
    </div>
    {#if e}<p class="text-xs text-danger-ink" role="alert">{e}</p>{/if}
  </li>
{/snippet}

<div class="flex flex-col gap-3">
  <div class="flex items-center gap-2 text-sm text-ink-2">
    Match
    <Segmented label="Combine top-level rules with" size="sm" options={[{ value: 'and', label: 'all (AND)' }, { value: 'or', label: 'any (OR)' }]} bind:value={rules.combinator} onchange={changed} />
  </div>
  <ol class="flex flex-col gap-2">
    {#each rules.conditions as c, i (i)}
      {#if c.kind === 'group'}
        <li class="rounded-md border border-line bg-surface-2 p-2.5">
          <div class="mb-2 flex items-center gap-2 text-xs text-ink-2">
            Group: match
            <Segmented label="Combine rules in group {i + 1} with" size="sm" options={[{ value: 'and', label: 'all' }, { value: 'or', label: 'any' }]} bind:value={c.combinator} onchange={changed} />
            <span class="flex-1"></span>
            <Button variant="ghost" size="sm" {disabled} onclick={() => { rules.conditions.splice(i, 1); changed(); }}>Remove group</Button>
          </div>
          <ol class="flex flex-col gap-2">
            {#each c.conditions as cc, j (j)}
              {@render condition(cc, c.conditions as Item[], j, `${prefix}.conditions.${i}.conditions.${j}`, `Group ${i + 1} rule ${j + 1}`)}
            {/each}
          </ol>
          <Button size="sm" class="mt-2" {disabled} onclick={() => { c.conditions.push(newAttr()); changed(); }}>Add rule to group</Button>
        </li>
      {:else}
        {@render condition(c, rules.conditions as Item[], i, `${prefix}.conditions.${i}`, `Rule ${i + 1}`)}
      {/if}
    {/each}
  </ol>
  <div class="flex gap-2" id="{idPrefix}-actions">
    <Button size="sm" {disabled} onclick={() => { rules.conditions.push(newAttr()); changed(); }}>Add rule</Button>
    <Button size="sm" {disabled} onclick={() => { rules.conditions.push({ kind: 'group', combinator: rules.combinator === 'and' ? 'or' : 'and', conditions: [newAttr()] }); changed(); }}>Add group</Button>
  </div>
</div>
