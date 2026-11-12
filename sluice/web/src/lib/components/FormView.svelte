<script lang="ts">
  import { validateForm } from '../engine';
  import type { FormField } from '../types';
  import Icon from './Icon.svelte';

  let {
    fields,
    submitLabel = 'Submit',
    busy = false,
    onsubmit,
    onsample
  }: {
    fields: FormField[];
    submitLabel?: string;
    busy?: boolean;
    onsubmit: (data: Record<string, unknown>) => void;
    onsample?: boolean;
  } = $props();

  let values = $state<Record<string, unknown>>({});
  let errors = $state<Record<string, string>>({});
  const uid = 'f' + Math.random().toString(36).slice(2, 7);

  function submit(e: SubmitEvent) {
    e.preventDefault();
    errors = validateForm(fields, values);
    if (Object.keys(errors).length) return;
    onsubmit({ ...values });
    values = {};
  }

  function sample() {
    const v: Record<string, unknown> = {};
    for (const f of fields) {
      if (f.type === 'number') v[f.key] = [240, 1850, 75, 4200][Math.floor(Math.random() * 4)];
      else if (f.type === 'boolean') v[f.key] = Math.random() > 0.35;
      else if (f.type === 'select') v[f.key] = f.options?.[Math.floor(Math.random() * (f.options?.length ?? 1))] ?? '';
      else if (f.type === 'textarea') v[f.key] = 'Client offsite in Denver — flights and two nights hotel.';
      else v[f.key] = f.key.includes('company') ? 'Northwind Labs' : 'Looks good';
    }
    values = v;
    errors = {};
  }
</script>

<form class="flex flex-col gap-3" onsubmit={submit} novalidate>
  {#if fields.length === 0}
    <p class="rounded-lg border border-dashed border-ink-600 px-3 py-2 text-xs text-mist-400">This task has no fields — just mark it done.</p>
  {/if}
  {#each fields as f (f.key)}
    {@const id = `${uid}-${f.key}`}
    {#if f.type === 'boolean'}
      <label class="flex cursor-pointer items-center gap-3 rounded-lg border border-ink-600 bg-ink-950/40 px-3 py-2 text-[13px] hover:border-ink-500">
        <input type="checkbox" class="peer sr-only" checked={!!values[f.key]} onchange={(e) => (values[f.key] = e.currentTarget.checked)} />
        <span class="relative h-5 w-9 rounded-full bg-ink-600 transition peer-checked:bg-tide-500 peer-focus-visible:ring-2 peer-focus-visible:ring-tide-400 after:absolute after:top-0.5 after:left-0.5 after:size-4 after:rounded-full after:bg-mist-100 after:transition peer-checked:after:translate-x-4"></span>
        {f.label}
      </label>
    {:else}
      <div>
        <label class="label" for={id}>{f.label}{#if f.required}<span class="text-brass-400"> *</span>{/if}</label>
        {#if f.type === 'textarea'}
          <textarea {id} rows="3" class="field resize-none {errors[f.key] ? 'invalid' : ''}" bind:value={values[f.key] as string}></textarea>
        {:else if f.type === 'select'}
          <select {id} class="field {errors[f.key] ? 'invalid' : ''}" bind:value={values[f.key]}>
            <option value={undefined}>Choose…</option>
            {#each f.options ?? [] as o (o)}<option value={o}>{o}</option>{/each}
          </select>
        {:else}
          <input
            {id}
            type={f.type === 'number' ? 'number' : 'text'}
            inputmode={f.type === 'number' ? 'decimal' : undefined}
            class="field {f.type === 'number' ? 'font-mono' : ''} {errors[f.key] ? 'invalid' : ''}"
            bind:value={values[f.key]}
          />
        {/if}
        {#if errors[f.key]}<p class="mt-1 text-[11px] text-coral-400">{errors[f.key]}</p>{/if}
      </div>
    {/if}
  {/each}
  <div class="flex items-center gap-2 pt-1">
    <button class="btn-primary flex-1" type="submit" disabled={busy}><Icon name="check" size={15} stroke={2.2} /> {submitLabel}</button>
    {#if onsample}
      <button class="btn" type="button" onclick={sample} title="Fill with sample data"><Icon name="sparkle" size={14} /> Sample</button>
    {/if}
  </div>
</form>
