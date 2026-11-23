<script lang="ts">
  import { api, unwrap, ApiError, isAbort } from '../../api/client';
  import type { ItemDetail, Label, LabelRule, ReachPreview } from '../../api/types';
  import { Resource } from '../../resource.svelte';
  import { session } from '../../session.svelte';
  import { toasts } from '../../toast.svelte';
  import { LABELS, labelName } from '../../format';
  import { Debounced } from '../../debounce';
  import LabelPill from '../../components/ui/LabelPill.svelte';
  import Button from '../../components/ui/Button.svelte';
  import ImpactSummary from '../../components/domain/ImpactSummary.svelte';

  let { item, onchanged }: { item: ItemDetail; onchanged: () => void } = $props();

  const rules = new Resource<LabelRule[]>();
  $effect(() => {
    void rules.load(async (signal) => (await unwrap(api.GET('/label-rules', { signal }))).rules);
  });

  const current = $derived(item.label.own ?? null);
  let choice = $derived<Label | null>(item.label.own ?? null);
  const dirty = $derived(choice !== current);

  let preview = $state<ReachPreview | null>(null);
  let pError = $state<ApiError | null>(null);
  let saving = $state(false);
  let saveError = $state<string | null>(null);

  const runPreview = new Debounced(async (signal: AbortSignal, label: Label | null) => {
    preview = null;
    pError = null;
    try {
      preview = await unwrap(api.POST('/reach/preview', { body: { changes: [{ op: 'item_label', item_id: item.id, label }] }, signal }));
    } catch (e) {
      if (!isAbort(e)) pError = e instanceof ApiError ? e : null;
    }
  });
  $effect(() => {
    const c = choice;
    if (c !== current) runPreview.run(c);
    else runPreview.cancel();
  });
  $effect(() => () => runPreview.cancel());

  function ruleText(l: Label): string {
    const r = rules.data?.find((x) => x.label === l);
    if (!r) return '';
    const part = (v: string | undefined, what: string) => `${v === 'block' ? 'Blocks' : 'Allows'} ${what}`;
    return [part(r.external_access, 'external guests'), part(r.agent_access, 'agents'), part(r.share_links, 'share links')].join(' · ');
  }

  async function save() {
    if (!preview) return;
    saving = true;
    saveError = null;
    try {
      const r = await unwrap(api.PUT('/items/{item_id}/label', { params: { path: { item_id: item.id } }, body: { label: choice, if_policy_version: preview.policy_version } }));
      toasts.show(choice ? `Labeled ${item.name} ${labelName(choice)}` : `Cleared the label on ${item.name}`);
      preview = null;
      onchanged();
      choice = r.item.label.own ?? null;
    } catch (e) {
      if (e instanceof ApiError && e.code === 'stale_policy') {
        saveError = `${e.detail} The preview was refreshed.`;
        runPreview.run(choice);
      } else saveError = e instanceof ApiError ? e.detail : 'Saving failed.';
    } finally {
      saving = false;
    }
  }

  const reason = $derived(session.writeBlock ?? (item.can.includes('set_label') ? null : (item.read_only_reason ?? 'You need Manager on this item to change its label')));
  const inherited = $derived(item.label.inherited_from);
</script>

<div class="flex flex-col gap-4 p-4">
  <fieldset class="flex flex-col gap-1">
    <legend class="mb-2 text-xs font-semibold text-muted">Label</legend>
    <label class="flex cursor-pointer items-start gap-3 rounded-md border px-3 py-2 {choice === null ? 'border-accent bg-accent-soft' : 'border-line hover:bg-sunken/60'}">
      <input type="radio" name="label-{item.id}" class="mt-1 accent-(--c-accent)" checked={choice === null} disabled={!!reason} onchange={() => (choice = null)} />
      <span class="flex flex-col gap-0.5">
        <span class="font-semibold text-ink">Inherit</span>
        <span class="text-xs text-muted">
          {#if inherited && item.label.effective}{labelName(item.label.effective)} from <span class="font-mono">{inherited.path}</span>{:else}No label above this item{/if}
        </span>
      </span>
    </label>
    {#each LABELS as l (l)}
      <label class="flex cursor-pointer items-start gap-3 rounded-md border px-3 py-2 {choice === l ? 'border-accent bg-accent-soft' : 'border-line hover:bg-sunken/60'}">
        <input type="radio" name="label-{item.id}" class="mt-1 accent-(--c-accent)" checked={choice === l} disabled={!!reason} onchange={() => (choice = l)} />
        <span class="flex flex-col gap-1">
          <LabelPill label={l} />
          <span class="text-xs text-muted">{ruleText(l)}</span>
        </span>
      </label>
    {/each}
  </fieldset>
  {#if reason}<p class="text-xs text-muted">{reason}</p>{/if}

  {#if dirty}
    <section aria-label="Impact preview" class="rounded-md border border-line bg-surface p-3">
      <h3 class="mb-2 text-xs font-semibold text-muted">If you save</h3>
      <ImpactSummary {preview} loading={!preview && !pError} error={pError} />
      {#if saveError}<p role="alert" class="mt-3 rounded-md bg-danger-soft px-3 py-2 text-sm text-danger">{saveError}</p>{/if}
      <div class="mt-3 flex justify-end gap-2">
        <Button onclick={() => (choice = current)}>Discard</Button>
        <Button variant="primary" loading={saving} disabled={!preview} disabledReason={reason} onclick={save}>Save label</Button>
      </div>
    </section>
  {/if}
</div>
