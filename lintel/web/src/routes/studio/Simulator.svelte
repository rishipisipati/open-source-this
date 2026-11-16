<script lang="ts">
  import type { Studio } from './studio.svelte';
  import { api } from '../../lib/api/client';
  import Combobox, { type ComboItem } from '../../lib/ui/Combobox.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import OutcomeChip from '../../lib/ui/OutcomeChip.svelte';
  import Trace from '../../lib/ui/Trace.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import { refs } from '../../lib/stores/refs.svelte';
  import { PLATFORMS, RISKS, COUNTRIES, cap, REASON_TEXT } from '../../lib/util';

  let { studio }: { studio: Studio } = $props();
  let userInput: HTMLInputElement | undefined = $state();
  let traceOpen = $state(true);
  export function focusUser() {
    userInput?.focus();
  }

  async function searchUsers(q: string): Promise<ComboItem[]> {
    const { data } = await api.GET('/api/v1/users', { params: { query: { q: q || undefined, limit: 20 } } });
    return (data?.items ?? []).map((u) => ({ id: u.id, label: u.display_name, secondary: u.email, country: u.country }));
  }
  const appItems = $derived(refs.apps.map((a) => ({ id: a.id, label: a.display_name, secondary: a.policy.name })));
  const appValue = $derived(appItems.find((a) => a.id === studio.simCtx.app_id) ?? null);
  const countries = $derived.by(() => {
    const list = [...COUNTRIES];
    if (studio.simCtx.country && !list.some((c) => c.code === studio.simCtx.country)) list.unshift({ code: studio.simCtx.country, name: studio.simCtx.country });
    return list.map((c) => ({ value: c.code, label: c.name }));
  });

  function changed() {
    void studio.runSimulate();
    if (studio.useSimCtx) studio.scheduleEval();
  }

  const d = $derived(studio.sim?.decision);
  const pub = $derived(studio.sim?.published);
  const reasonLine = $derived.by(() => {
    if (!d) return '';
    if (d.reason === 'rule' && d.matched_position) return `Matched rule ${d.matched_position}: ${d.matched_rule_name}`;
    if (d.reason === 'default_rule') return 'No rule matched; the default rule applies';
    if (d.reason === 'factor_not_enrolled') return `Matched rule ${d.matched_position ?? ''}: ${d.matched_rule_name ?? ''}, but no matching factor is enrolled`;
    return REASON_TEXT[d.reason];
  });
  const differs = $derived(!!(d && pub && (pub.outcome !== d.outcome || (d.outcome === 'mfa' && (pub.factor ?? null) !== (d.factor ?? null)))));
</script>

<div class="grid gap-0 md:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]">
  <form class="grid grid-cols-2 content-start gap-x-3 gap-y-3 border-border p-4 md:border-r" onsubmit={(e) => e.preventDefault()} aria-label="Simulation context">
    <Combobox id="sim-user" label="User" source={searchUsers} bind:value={studio.simCtx.user} bind:inputEl={userInput} placeholder="Pick a person"
      onselect={(it) => { const c = (it as ComboItem & { country?: string }).country; if (c) studio.simCtx.country = c; changed(); }} />
    <Combobox id="sim-app" label="App" source={appItems} value={appValue} placeholder="Pick an app" onselect={(it) => { studio.simCtx.app_id = it.id; changed(); }} />
    <Select id="sim-zone" label="Network zone" bind:value={studio.simCtx.zone_id} onchange={changed} options={refs.zones.map((z) => ({ value: z.id, label: z.name }))} />
    <Select id="sim-country" label="Country" bind:value={studio.simCtx.country} onchange={changed} options={countries} />
    <Select id="sim-platform" label="Device" bind:value={studio.simCtx.platform} onchange={changed} options={PLATFORMS} />
    <fieldset>
      <legend class="label">Risk</legend>
      <div class="flex h-8 overflow-hidden rounded-sm border border-border-strong">
        {#each RISKS as r (r)}
          <label class="flex flex-1 cursor-pointer items-center justify-center border-r border-border text-sm last:border-r-0 has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-focus {studio.simCtx.risk === r ? 'bg-accent-soft font-semibold text-fg' : 'bg-raised text-muted'}">
            <input type="radio" name="sim-risk" class="sr-only" value={r} checked={studio.simCtx.risk === r} onchange={() => { studio.simCtx.risk = r; changed(); }} />{cap(r)}
          </label>
        {/each}
      </div>
    </fieldset>
  </form>

  <div class="min-w-0 p-4" aria-live="polite" aria-busy={studio.simLoading ? 'true' : 'false'} aria-label="Simulation result" role="region">
    {#if studio.simError}
      <p class="flex items-start gap-2 text-sm text-danger" role="alert"><Icon name="alert" class="mt-0.5" />{studio.simError}</p>
    {:else if !studio.simCtx.user || !studio.simCtx.app_id}
      <p class="text-sm text-muted">Pick a person and an app to see the decision and why.</p>
    {:else if !studio.sim}
      <div class="skeleton h-8 w-40"></div>
      <div class="skeleton mt-3 h-3 w-3/4"></div>
      <div class="skeleton mt-2 h-3 w-2/3"></div>
    {:else}
      <div class="transition-opacity {studio.simLoading ? 'opacity-60' : ''}">
        <div class="flex flex-wrap items-center gap-3">
          <OutcomeChip size="lg" outcome={studio.sim.decision.outcome} factor={studio.sim.decision.factor} frequency={null} />
          {#if pub}
            <span class="text-sm text-muted">
              {#if differs}vs published: was {pub.outcome === 'mfa' ? 'MFA' : cap(pub.outcome)} in v{pub.version}{:else}Same as v{pub.version}{/if}
            </span>
          {/if}
        </div>
        <p class="mt-2 text-sm">{reasonLine}</p>
        {#if !studio.sim.app_uses_policy}<p class="mt-1 text-xs text-warn">This app is guarded by a different policy; result is hypothetical.</p>{/if}
        <div class="mt-3">
          <button type="button" class="mb-1 inline-flex items-center gap-1 text-xs font-semibold text-muted hover:text-fg" aria-expanded={traceOpen} onclick={() => (traceOpen = !traceOpen)}>
            <Icon name={traceOpen ? 'chevron-down' : 'chevron-right'} size={12} />Decision trace
          </button>
          {#if traceOpen}<Trace trace={studio.sim.trace} decision={studio.sim.decision} />{/if}
        </div>
      </div>
    {/if}
  </div>
</div>
