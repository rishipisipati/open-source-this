<script lang="ts">
  import type { S } from '../../lib/api/client';
  import Button from '../../lib/ui/Button.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import { refs } from '../../lib/stores/refs.svelte';
  import { PLATFORMS, RISKS, cap } from '../../lib/util';
  import { FIELD_OPS, FIELD_LABEL, OP_LABEL, defaultCondition, type Field } from './conditions';

  let {
    initial,
    usedFields,
    onapply,
    onremove,
    oncancel,
  }: { initial: S['Condition'] | null; usedFields: Field[]; onapply: (c: S['Condition']) => void; onremove?: () => void; oncancel: () => void } = $props();

  const allFields: Field[] = ['group', 'app', 'zone', 'country', 'platform', 'risk'];
  const fields = $derived(allFields.filter((f) => f === initial?.field || !usedFields.includes(f)));
  // svelte-ignore state_referenced_locally
  let cond = $state<S['Condition']>(initial ? { ...initial, values: [...initial.values] } : defaultCondition(allFields.find((f) => !usedFields.includes(f)) ?? 'group'));
  // svelte-ignore state_referenced_locally
  let countryText = $state(cond.field === 'country' ? cond.values.join(', ') : '');
  let error = $state<string | null>(null);
  const uid = Math.random().toString(36).slice(2, 8);

  function setField(f: string) {
    cond = defaultCondition(f as Field);
    countryText = '';
    error = null;
  }
  const options = $derived.by((): { value: string; label: string }[] => {
    switch (cond.field) {
      case 'group':
        return refs.groups.map((g) => ({ value: g.id, label: g.name }));
      case 'app':
        return refs.apps.map((a) => ({ value: a.id, label: a.display_name }));
      case 'zone':
        return refs.zones.map((z) => ({ value: z.id, label: z.name }));
      case 'platform':
        return PLATFORMS;
      default:
        return [];
    }
  });
  function toggle(v: string) {
    cond.values = cond.values.includes(v) ? cond.values.filter((x) => x !== v) : [...cond.values, v];
  }
  function apply(e: SubmitEvent) {
    e.preventDefault();
    if (cond.field === 'country') {
      const codes = countryText.split(/[\s,]+/).map((s) => s.trim().toUpperCase()).filter(Boolean);
      if (!codes.length || codes.some((c) => !/^[A-Z]{2}$/.test(c))) {
        error = 'Enter two-letter country codes, like DE, FR.';
        return;
      }
      cond.values = [...new Set(codes)];
    }
    if (!cond.values.length) {
      error = 'Pick at least one value.';
      return;
    }
    onapply({ field: cond.field, op: cond.op, values: cond.field === 'risk' ? [cond.values[0]!] : cond.values });
  }
</script>

<form onsubmit={apply} class="space-y-3">
  <div class="grid grid-cols-2 gap-2">
    <Select id="cf-{uid}" label="Field" value={cond.field} onchange={(e) => setField((e.currentTarget as HTMLSelectElement).value)} options={fields.map((f) => ({ value: f, label: FIELD_LABEL[f] }))} />
    <Select id="co-{uid}" label="Operator" bind:value={cond.op} options={FIELD_OPS[cond.field].map((o) => ({ value: o, label: OP_LABEL[o] }))} disabled={FIELD_OPS[cond.field].length < 2} />
  </div>
  {#if cond.field === 'country'}
    <div>
      <label class="label" for="cc-{uid}">Countries (ISO codes)</label>
      <input id="cc-{uid}" class="field font-mono" placeholder="DE, FR, US" bind:value={countryText} aria-invalid={error ? 'true' : undefined} aria-describedby={error ? `ce-${uid}` : undefined} />
    </div>
  {:else if cond.field === 'risk'}
    <fieldset>
      <legend class="label">Risk level</legend>
      <div class="flex gap-1">
        {#each RISKS as r (r)}
          <label class="flex h-8 flex-1 cursor-pointer items-center justify-center rounded-sm border text-sm {cond.values[0] === r ? 'border-accent bg-accent-soft font-semibold' : 'border-border-strong bg-raised'}">
            <input type="radio" class="sr-only" name="risk-{uid}" value={r} checked={cond.values[0] === r} onchange={() => (cond.values = [r])} />{cap(r)}
          </label>
        {/each}
      </div>
    </fieldset>
  {:else}
    <fieldset>
      <legend class="label">Values</legend>
      <div class="max-h-48 space-y-0.5 overflow-y-auto rounded-sm border border-border bg-surface p-1">
        {#each options as o (o.value)}
          <label class="flex cursor-pointer items-center gap-2 rounded-sm px-2 py-1 text-sm hover:bg-sunken">
            <input type="checkbox" class="accent-accent" checked={cond.values.includes(o.value)} onchange={() => toggle(o.value)} />{o.label}
          </label>
        {:else}
          <p class="px-2 py-1 text-xs text-muted">Nothing to pick yet.</p>
        {/each}
      </div>
    </fieldset>
  {/if}
  {#if error}<p id="ce-{uid}" class="text-xs text-danger" role="alert">{error}</p>{/if}
  <div class="flex items-center gap-2 pt-1">
    {#if onremove}<Button type="button" variant="ghost" size="sm" class="text-danger" onclick={onremove}>Remove</Button>{/if}
    <span class="flex-1"></span>
    <Button type="button" size="sm" onclick={oncancel}>Cancel</Button>
    <Button type="submit" size="sm" variant="primary">Apply</Button>
  </div>
</form>
