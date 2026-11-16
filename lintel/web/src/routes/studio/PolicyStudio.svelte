<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { Studio } from './studio.svelte';
  import RuleList from './RuleList.svelte';
  import Simulator from './Simulator.svelte';
  import Heatmap from './Heatmap.svelte';
  import HistoryDrawer from './HistoryDrawer.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Modal from '../../lib/ui/Modal.svelte';
  import ErrorPanel from '../../lib/ui/ErrorPanel.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import { layers } from '../../lib/stores/layers.svelte';
  import { ui } from '../../lib/stores/palette.svelte';
  import { isTyping } from '../../lib/util';

  let { id }: { id: string } = $props();
  // svelte-ignore state_referenced_locally
  const studio = new Studio(id);
  let ruleList: ReturnType<typeof RuleList> | undefined = $state();
  let simulator: ReturnType<typeof Simulator> | undefined = $state();
  let modal = $state<null | 'publish' | 'discard' | { revert: number }>(null);
  let history = $state(false);
  let publishing = $state(false);
  let preparing = $state(false);

  const tickTimer = setInterval(() => (studio.now = Date.now()), 15_000);
  onDestroy(() => {
    clearInterval(tickTimer);
    void studio.flush();
  });
  onMount(async () => {
    await studio.load();
    if (ui.take('publish')) void openPublish();
  });

  const p = $derived(studio.policy);
  const changeCount = $derived(studio.changes.length);
  const publishBlock = $derived(
    !studio.hasChanges && studio.saveState !== 'pending' && studio.saveState !== 'saving'
      ? 'No changes to publish'
      : studio.impactError || !studio.impact
        ? 'Impact must load before you can publish'
        : null,
  );
  const sim = $derived(studio.sim);
  const matchedRuleId = $derived(sim && sim.decision.reason !== 'default_rule' ? sim.decision.matched_rule_id : null);
  const matchedDefault = $derived(sim?.decision.reason === 'default_rule');

  async function openPublish() {
    preparing = true;
    await studio.flush();
    preparing = false;
    if (!studio.hasChanges) return;
    modal = 'publish';
  }
  async function doPublish() {
    publishing = true;
    const r = await studio.publish();
    publishing = false;
    if (r !== 'error') modal = null;
  }

  function onkey(e: KeyboardEvent) {
    if (e.defaultPrevented || layers.any || !p) return;
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key === 'Enter') {
      e.preventDefault();
      if (!publishBlock) void openPublish();
      return;
    }
    if (mod && e.key.toLowerCase() === 'z' && !e.shiftKey && !isTyping(e)) {
      e.preventDefault();
      studio.undo();
      return;
    }
    if (isTyping(e) || mod || e.altKey) return;
    if (e.key === 'n') {
      e.preventDefault();
      void ruleList?.addRule();
    } else if (e.key === 'c') {
      e.preventDefault();
      studio.onlyChanged = !studio.onlyChanged;
    } else if (e.key === 's') {
      e.preventDefault();
      simulator?.focusUser();
    }
  }

  function traceUser(userId: string, name: string, appId: string) {
    studio.simCtx.user = { id: userId, label: name };
    studio.simCtx.app_id = appId;
    void studio.runSimulate();
    document.getElementById('sim-title')?.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
    simulator?.focusUser();
  }
</script>

<svelte:window onkeydown={onkey} />

{#if studio.loadError}
  <div class="p-6">
    <h1 tabindex="-1" data-page-title class="mb-4 font-display text-2xl font-[560] outline-none">Policy Studio</h1>
    <ErrorPanel message={studio.loadError} onretry={() => studio.load()} />
  </div>
{:else}
  <div class="flex flex-wrap items-start gap-4 border-b border-border px-6 py-4">
    <div class="min-w-0 flex-1">
      <div class="flex flex-wrap items-center gap-3">
        {#if p}
          <h1 tabindex="-1" data-page-title class="font-display text-2xl font-[560] outline-none">{p.name}</h1>
          {#if studio.hasChanges}<Badge tone="warn">{changeCount} {changeCount === 1 ? 'change' : 'changes'}</Badge>{:else}<Badge>No changes</Badge>{/if}
        {:else}
          <h1 tabindex="-1" data-page-title class="sr-only">Policy Studio</h1>
          <Skeleton class="h-8 w-64" />
        {/if}
      </div>
      {#if p}
        <p class="mt-0.5 text-sm text-muted">
          Draft based on v{studio.publishedVersion} · <span aria-live="polite">{studio.saveText}</span> · applies to {p.apps.length} {p.apps.length === 1 ? 'app' : 'apps'}
        </p>
      {/if}
    </div>
    <div class="flex items-center gap-2">
      <Button variant="ghost" onclick={() => (history = true)} disabled={!p}><Icon name="history" size={14} />History</Button>
      <Button onclick={() => (modal = 'discard')} disabled={!p || !studio.hasChanges} disabledReason="No changes to discard">Discard draft</Button>
      <Button variant="primary" onclick={openPublish} loading={preparing} disabled={!p || !!publishBlock} disabledReason={publishBlock ?? undefined} aria-keyshortcuts="Control+Enter">Publish…</Button>
    </div>
  </div>

  <div class="flex flex-col gap-5 p-6 min-[1280px]:flex-row">
    <section aria-labelledby="rules-title" class="card flex min-w-0 flex-col self-start min-[1280px]:min-w-[440px] min-[1280px]:flex-[5]">
      <div class="flex items-center gap-3 border-b border-border px-4 py-3">
        <h2 id="rules-title" class="section-title mr-auto">Rules · priority order</h2>
        <span class="hidden text-xs text-muted sm:inline">Alt+↑/↓ to reorder</span>
        <Button size="sm" onclick={() => ruleList?.addRule()} disabled={!p}><Icon name="plus" size={12} />Add rule</Button>
      </div>
      <RuleList bind:this={ruleList} {studio} {matchedRuleId} {matchedDefault} />
    </section>

    <div class="flex min-w-0 flex-col gap-5 min-[1280px]:flex-[7]">
      <section aria-labelledby="sim-title" class="card">
        <div class="flex items-center border-b border-border px-4 py-3">
          <h2 id="sim-title" class="section-title mr-auto">Simulator</h2>
          <span class="text-xs text-muted">Live{studio.lastEvalMs !== null ? ` · ${studio.lastEvalMs} ms` : ''}</span>
        </div>
        <Simulator bind:this={simulator} {studio} />
      </section>
      <section aria-labelledby="impact-title" class="card">
        <Heatmap {studio} ontrace={traceUser} />
        <p class="border-t border-border px-4 py-2 text-xs {publishBlock ? 'text-muted' : 'text-success'}">
          {#if publishBlock === 'No changes to publish'}No changes vs v{studio.publishedVersion}. Edit a rule to see who it affects.{:else if publishBlock}{publishBlock}.{:else}Ready to publish: impact is current for this draft.{/if}
        </p>
      </section>
    </div>
  </div>
{/if}

{#if modal === 'publish' && p}
  {@const c = studio.impact?.counters}
  <Modal title="Publish {changeCount} {changeCount === 1 ? 'change' : 'changes'} to {p.name}?" width={560} onclose={() => (modal = null)}>
    <ul class="list-disc space-y-1 pl-5">
      {#each studio.changes as ch, i (i)}<li>{ch.summary}</li>{/each}
    </ul>
    {#if c}
      <p class="mt-3 rounded-sm bg-sunken p-2 text-sm">
        {c.newly_denied} {c.newly_denied === 1 ? 'person' : 'people'} newly denied · {c.newly_mfa} newly asked for MFA · {c.no_longer_mfa} no longer asked for MFA{#if c.newly_allowed} · {c.newly_allowed} newly allowed{/if}
      </p>
    {/if}
    {#snippet footer()}
      <Button onclick={() => (modal = null)}>Cancel</Button>
      <Button variant="primary" loading={publishing} onclick={doPublish}>Publish v{studio.publishedVersion + 1}</Button>
    {/snippet}
  </Modal>
{:else if modal === 'discard'}
  <Modal title="Discard draft?" alert initial="[data-safe]" onclose={() => (modal = null)}>
    <p>This throws away {changeCount} {changeCount === 1 ? 'change' : 'changes'} and resets the draft to v{studio.publishedVersion}.</p>
    {#snippet footer()}
      <Button data-safe onclick={() => (modal = null)}>Cancel</Button>
      <Button variant="danger-solid" onclick={async () => { modal = null; await studio.discard(); }}>Discard draft</Button>
    {/snippet}
  </Modal>
{:else if modal && typeof modal === 'object'}
  {@const v = modal.revert}
  <Modal title="Revert to v{v}?" alert initial="[data-safe]" onclose={() => (modal = null)}>
    <p>This replaces your draft with v{v}. You can still discard it.</p>
    {#snippet footer()}
      <Button data-safe onclick={() => (modal = null)}>Cancel</Button>
      <Button variant="primary" onclick={async () => { modal = null; history = false; await studio.revertTo(v); }}>Revert to v{v}</Button>
    {/snippet}
  </Modal>
{/if}

{#if history && p}
  <HistoryDrawer policyId={id} current={studio.publishedVersion} onclose={() => (history = false)} onrevert={(v) => (modal = { revert: v })} />
{/if}
