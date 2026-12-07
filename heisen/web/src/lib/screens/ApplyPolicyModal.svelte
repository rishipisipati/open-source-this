<script lang="ts">
  import { api, unwrap, ApiError } from '../api/client';
  import type { PolicySim } from '../state/policy.svelte';
  import { session } from '../state/session.svelte';
  import { toasts } from '../state/toasts.svelte';
  import { shortDate, plural } from '../format';
  import Modal from '../ui/Modal.svelte';
  import Button from '../ui/Button.svelte';

  let {
    open,
    sim,
    onclose,
    ondone,
  }: { open: boolean; sim: PolicySim; onclose: () => void; ondone: () => void } = $props();
  let days = $state(14);
  let busy = $state(false);
  let error = $state<string | null>(null);
  $effect(() => {
    if (open) {
      days = sim.saved?.expires_in_days ?? 14;
      error = null;
    }
  });
  const imp = $derived(sim.result?.impact);
  const ins = $derived(sim.result?.changes.filter((c) => c.change === 'in').length ?? 0);
  const outs = $derived(sim.result?.changes.filter((c) => c.change === 'out').length ?? 0);

  async function apply() {
    if (days < 1 || days > 90) {
      error = 'Expiry must be 1 to 90 days.';
      return;
    }
    busy = true;
    error = null;
    try {
      const r = await unwrap(
        api.POST('/api/v1/projects/{p}/policy/apply', {
          params: { path: { p: session.slug } },
          body: { ...sim.draft, expires_in_days: days },
        }),
      );
      toasts.push(
        `Applied policy: ${num(r.quarantined)} quarantined${r.released ? `, ${num(r.released)} released` : ''}, expires ${shortDate(r.expires_at)}.`,
      );
      onclose();
      ondone();
    } catch (e) {
      error =
        e instanceof ApiError && e.problem?.detail ? e.problem.detail : "Couldn't apply the policy. Retry.";
    } finally {
      busy = false;
    }
  }
  const num = (n: number) => n.toLocaleString('en-US');
</script>

<Modal {open} title="Quarantine {plural(ins, 'test')} for {days} days?" {onclose}>
  <ul class="mb-3 space-y-1">
    <li><span class="mono text-text">+{ins}</span> newly quarantined by policy</li>
    <li><span class="mono text-text">−{outs}</span> policy quarantines released</li>
    <li>
      <span class="mono" style="color:var(--s-broken)">{imp?.risk_hidden_failures ?? 0}</span> real failures would
      be hidden
    </li>
  </ul>
  <p class="mb-3">
    Manual quarantines are never touched. Quarantined tests may fail without blocking merges.
  </p>
  <div class="field">
    <label for="apply-days">Expires in (days)</label>
    <input
      id="apply-days"
      class="input mono w-28"
      type="number"
      min="1"
      max="90"
      bind:value={days}
      data-autofocus
    />
  </div>
  {#if error}<p class="err mt-2" role="alert">{error}</p>{/if}
  {#snippet actions()}
    <Button variant="ghost" onclick={onclose}>Cancel</Button>
    <Button variant="primary" loading={busy} onclick={apply}>
      Quarantine {plural(ins, 'test')} for {days} days
    </Button>
  {/snippet}
</Modal>
