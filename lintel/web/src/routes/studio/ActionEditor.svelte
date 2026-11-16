<script lang="ts">
  import type { S } from '../../lib/api/client';
  import Button from '../../lib/ui/Button.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import Icon from '../../lib/ui/Icon.svelte';

  let { initial, onapply, oncancel }: { initial: S['Action']; onapply: (a: S['Action']) => void; oncancel: () => void } = $props();
  // svelte-ignore state_referenced_locally
  let type = $state(initial.type);
  // svelte-ignore state_referenced_locally
  let factor = $state<string>(initial.factor ?? 'any');
  // svelte-ignore state_referenced_locally
  let frequency = $state<string>(initial.frequency ?? 'every_signin');
  // svelte-ignore state_referenced_locally
  let hours = $state(String(initial.hours ?? 8));
  let error = $state<string | null>(null);
  const uid = Math.random().toString(36).slice(2, 8);
  const TYPES = [
    { v: 'allow', l: 'Allow', i: 'check', c: 'text-allow' },
    { v: 'mfa', l: 'MFA', i: 'mfa', c: 'text-mfa' },
    { v: 'deny', l: 'Deny', i: 'deny', c: 'text-deny' },
  ] as const;

  function apply(e: SubmitEvent) {
    e.preventDefault();
    if (type !== 'mfa') return onapply({ type });
    if (frequency === 'hours') {
      const h = Number(hours);
      if (!Number.isInteger(h) || h < 1 || h > 720) {
        error = 'Enter a whole number of hours from 1 to 720.';
        return;
      }
      return onapply({ type, factor: factor as 'any', frequency: 'hours', hours: h });
    }
    onapply({ type, factor: factor as 'any', frequency: 'every_signin' });
  }
</script>

<form onsubmit={apply} class="space-y-3">
  <fieldset>
    <legend class="label">Outcome</legend>
    <div class="flex gap-1">
      {#each TYPES as t (t.v)}
        <label class="flex h-8 flex-1 cursor-pointer items-center justify-center gap-1.5 rounded-sm border text-sm {type === t.v ? 'border-accent bg-accent-soft font-semibold' : 'border-border-strong bg-raised'}">
          <input type="radio" class="sr-only" name="type-{uid}" value={t.v} checked={type === t.v} onchange={() => (type = t.v)} />
          <Icon name={t.i} size={12} class={t.c} />{t.l}
        </label>
      {/each}
    </div>
  </fieldset>
  {#if type === 'mfa'}
    <div class="grid grid-cols-2 gap-2">
      <Select id="af-{uid}" label="Factor" bind:value={factor} options={[{ value: 'any', label: 'Any factor' }, { value: 'webauthn', label: 'WebAuthn' }, { value: 'totp', label: 'TOTP' }]} />
      <Select id="aq-{uid}" label="How often" bind:value={frequency} options={[{ value: 'every_signin', label: 'Every sign-in' }, { value: 'hours', label: 'Every N hours' }]} />
    </div>
    {#if frequency === 'hours'}
      <div>
        <label class="label" for="ah-{uid}">Hours between prompts</label>
        <input id="ah-{uid}" class="field tabular" type="number" min="1" max="720" bind:value={hours} aria-invalid={error ? 'true' : undefined} />
      </div>
    {/if}
  {/if}
  {#if error}<p class="text-xs text-danger" role="alert">{error}</p>{/if}
  <div class="flex justify-end gap-2 pt-1">
    <Button type="button" size="sm" onclick={oncancel}>Cancel</Button>
    <Button type="submit" size="sm" variant="primary">Apply</Button>
  </div>
</form>
