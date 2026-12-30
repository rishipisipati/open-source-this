<script lang="ts" module>
  import type { CriteriaGroup, Criterion, CriteriaNode, Matcher } from '../../lib/api/types';

  export interface EditorCtx {
    errors: Record<string, string>;
    setLocal: (path: string, msg: string | null) => void;
    newKey: () => string;
  }

  export const RULE_KINDS = [
    { value: 'phrase', label: 'Phrase' },
    { value: 'number', label: 'Number' },
    { value: 'duration', label: 'Duration' },
    { value: 'recency', label: 'Recency' },
    { value: 'code', label: 'Code' },
  ] as const;

  export function phrasesOf(m: Matcher): string[] {
    if (m.kind === 'number') return m.labels;
    if (m.kind === 'code') return [];
    return m.phrases;
  }

  export function defaultMatcher(kind: Matcher['kind'], prev: Matcher): Matcher {
    const p = phrasesOf(prev).length ? [...phrasesOf(prev)] : [];
    switch (kind) {
      case 'phrase':
        return { kind, phrases: p, expect: 'present' };
      case 'number':
        return { kind, labels: p, comparator: 'gte', value: 0, unit: null };
      case 'duration':
        return { kind, phrases: p, min: 6, unit: 'weeks' };
      case 'recency':
        return { kind, phrases: p, within_months: 12 };
      case 'code':
        return { kind, system: 'icd10', prefixes: [] };
    }
  }

  export function newCriterion(key: string): Criterion {
    return { type: 'criterion', key, text: '', matcher: { kind: 'phrase', phrases: [], expect: 'present' } };
  }
  export function newGroup(key: string, childKey: string): CriteriaGroup {
    return { type: 'group', key, rule: 'any_of', n: null, children: [newCriterion(childKey)] };
  }
</script>

<script lang="ts">
  import Self from './TreeEditor.svelte';
  import Input from '../../lib/components/Input.svelte';
  import Select from '../../lib/components/Select.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Glyph from '../../lib/components/Glyph.svelte';

  // Recursive criteria-tree editor. Field paths match the API's 422 keys (tree.children[1].matcher.min).
  let {
    node,
    path,
    depth = 0,
    ctx,
    onremove,
    onmove,
  }: {
    node: CriteriaNode;
    path: string;
    depth?: number;
    ctx: EditorCtx;
    onremove?: () => void;
    onmove?: (dir: -1 | 1) => void;
  } = $props();

  const err = (f: string) => ctx.errors[`${path}.${f}`] ?? null;

  function list(v: string): string[] {
    return v
      .split(',')
      .map((x) => x.trim())
      .filter(Boolean);
  }

  function setList(field: string, v: string, apply: (xs: string[]) => void, what: string) {
    const xs = list(v);
    ctx.setLocal(`${path}.${field}`, xs.length ? null : `Enter at least one ${what}.`);
    if (xs.length) apply(xs);
  }

  function setInt(field: string, v: string, min: number, max: number, msg: string, apply: (n: number) => void) {
    const n = Number(v);
    const ok = v.trim() !== '' && Number.isInteger(n) && n >= min && n <= max;
    ctx.setLocal(`${path}.${field}`, ok ? null : msg);
    if (ok) apply(n);
  }

  function setNum(field: string, v: string, apply: (n: number) => void) {
    const ok = /^-?\d+(\.\d{1,3})?$/.test(v.trim());
    ctx.setLocal(`${path}.${field}`, ok ? null : 'Enter a number with up to 3 decimals.');
    if (ok) apply(Number(v));
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown') && onmove) {
      e.preventDefault();
      e.stopPropagation();
      onmove(e.key === 'ArrowUp' ? -1 : 1);
    }
  }

  function moveChild(g: CriteriaGroup, i: number, dir: -1 | 1) {
    const j = i + dir;
    if (j < 0 || j >= g.children.length) return;
    const [x] = g.children.splice(i, 1);
    if (x) g.children.splice(j, 0, x);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="flex flex-col gap-2" {onkeydown} data-path={path}>
  {#if node.type === 'group'}
    {@const g = node}
    <div class="flex flex-wrap items-end gap-2 {depth > 0 ? 'rounded-md border border-line-strong bg-surface p-3' : ''}">
      <Select
        label={depth === 0 ? 'Rule for all criteria' : 'Group rule'}
        class="w-40"
        options={[
          { value: 'all_of', label: 'All of' },
          { value: 'any_of', label: 'Any of' },
          { value: 'at_least', label: 'At least' },
        ]}
        bind:value={() => g.rule, (v) => {
          g.rule = v as CriteriaGroup['rule'];
          g.n = g.rule === 'at_least' ? Math.min(2, g.children.length) : null;
          ctx.setLocal(`${path}.n`, null);
        }}
        aria-describedby={err('rule') ? `${path}-rule-err` : undefined}
      />
      {#if g.rule === 'at_least'}
        <Input
          label="Number required"
          class="w-32"
          inputmode="numeric"
          value={String(g.n ?? '')}
          oninput={(e) => setInt('n', e.currentTarget.value, 1, g.children.length, `Enter a number from 1 to ${g.children.length}.`, (n) => (g.n = n))}
          error={err('n')}
        />
      {/if}
      <span class="flex-1"></span>
      {#if onremove}
        <Button size="sm" variant="ghost" onclick={onremove}><Glyph name="trash" /> Remove</Button>
      {/if}
      {#if err('children')}<p class="w-full text-xs text-danger-ink">{err('children')}</p>{/if}
      <div class="flex w-full flex-col gap-2 {depth > 0 ? 'pl-3' : ''}">
        {#each g.children as child, i (child.key)}
          <Self
            node={child}
            path="{path}.children[{i}]"
            depth={depth + 1}
            {ctx}
            onremove={g.children.length > 1 ? () => g.children.splice(i, 1) : undefined}
            onmove={(dir) => moveChild(g, i, dir)}
          />
        {/each}
        <div class="flex gap-2">
          <Button size="sm" onclick={() => g.children.push(newCriterion(ctx.newKey()))}><Glyph name="plus" /> Add criterion</Button>
          <Button size="sm" variant="ghost" onclick={() => g.children.push(newGroup(ctx.newKey(), ctx.newKey()))}><Glyph name="plus" /> Add group</Button>
        </div>
      </div>
    </div>
  {:else}
    {@const c = node}
    {@const m = c.matcher}
    <div class="flex flex-col gap-2 rounded-md border border-line bg-surface p-3">
      <div class="flex items-end gap-2">
        <Input
          label="Criterion text"
          class="min-w-0 flex-1"
          value={c.text}
          oninput={(e) => {
            const v = e.currentTarget.value;
            ctx.setLocal(`${path}.text`, v.trim() ? null : 'Enter the criterion text.');
            c.text = v;
          }}
          error={err('text')}
        />
        <Select
          label="Rule type"
          class="w-32"
          options={[...RULE_KINDS]}
          bind:value={() => m.kind, (v) => {
            c.matcher = defaultMatcher(v as Matcher['kind'], c.matcher);
          }}
        />
        {#if onremove}
          <Button size="sm" variant="ghost" class="mb-0.5" onclick={onremove}><Glyph name="trash" /> Remove</Button>
        {/if}
      </div>
      <div class="flex flex-wrap items-start gap-2">
        {#if m.kind === 'number'}
          <Input label="Labels" helper="Comma-separated" class="min-w-48 flex-1" value={m.labels.join(', ')} onchange={(e) => setList('matcher.labels', e.currentTarget.value, (xs) => (m.labels = xs), 'label')} error={err('matcher.labels')} />
          <Select
            label="Comparison"
            class="w-28"
            options={[
              { value: 'gte', label: '≥ at least' },
              { value: 'gt', label: '> above' },
              { value: 'lte', label: '≤ at most' },
              { value: 'lt', label: '< below' },
            ]}
            bind:value={() => m.comparator, (v) => (m.comparator = v as typeof m.comparator)}
          />
          <Input label="Value" class="w-24" inputmode="decimal" value={String(m.value)} oninput={(e) => setNum('matcher.value', e.currentTarget.value, (n) => (m.value = n))} error={err('matcher.value')} />
          <Input label="Unit" class="w-28" value={m.unit ?? ''} oninput={(e) => (m.unit = e.currentTarget.value.trim() || null)} error={err('matcher.unit')} />
        {:else if m.kind === 'code'}
          <Select
            label="Code system"
            class="w-28"
            options={[
              { value: 'icd10', label: 'ICD-10' },
              { value: 'cpt', label: 'CPT' },
            ]}
            bind:value={() => m.system, (v) => (m.system = v as typeof m.system)}
          />
          <Input label="Code prefixes" helper="Comma-separated, e.g. M54.1, M51" class="min-w-48 flex-1" value={m.prefixes.join(', ')} onchange={(e) => setList('matcher.prefixes', e.currentTarget.value.toUpperCase(), (xs) => (m.prefixes = xs), 'code prefix')} error={err('matcher.prefixes')} />
        {:else}
          <Input label="Phrases" helper="Comma-separated" class="min-w-48 flex-1" value={m.phrases.join(', ')} onchange={(e) => setList('matcher.phrases', e.currentTarget.value, (xs) => (m.phrases = xs), 'phrase')} error={err('matcher.phrases')} />
          {#if m.kind === 'phrase'}
            <Select
              label="Expect"
              class="w-32"
              options={[
                { value: 'present', label: 'Present' },
                { value: 'absent', label: 'Absent' },
              ]}
              bind:value={() => m.expect, (v) => (m.expect = v as typeof m.expect)}
            />
          {:else if m.kind === 'duration'}
            <Input label="At least" class="w-24" inputmode="numeric" value={String(m.min)} oninput={(e) => setInt('matcher.min', e.currentTarget.value, 1, 520, `Enter a number of ${m.unit}.`, (n) => (m.min = n))} error={err('matcher.min')} />
            <Select
              label="Unit"
              class="w-28"
              options={[
                { value: 'weeks', label: 'Weeks' },
                { value: 'months', label: 'Months' },
              ]}
              bind:value={() => m.unit, (v) => (m.unit = v as typeof m.unit)}
            />
          {:else if m.kind === 'recency'}
            <Input label="Within months" class="w-32" inputmode="numeric" value={String(m.within_months)} oninput={(e) => setInt('matcher.within_months', e.currentTarget.value, 1, 120, 'Enter a number of months from 1 to 120.', (n) => (m.within_months = n))} error={err('matcher.within_months')} />
          {/if}
        {/if}
      </div>
    </div>
  {/if}
</div>
