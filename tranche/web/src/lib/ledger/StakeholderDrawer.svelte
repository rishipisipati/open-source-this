<script lang="ts">
  /** Stakeholder create / edit drawer (F7). */
  import { untrack } from 'svelte';
  import Drawer from '../components/Drawer.svelte';
  import Button from '../components/Button.svelte';
  import TextInput from '../components/TextInput.svelte';
  import Segmented from '../components/Segmented.svelte';
  import { api, unwrap, ApiError, type Schemas } from '../api/client';
  import { problemText } from '../api/copy';
  import { invalidate } from '../stores/resource.svelte';
  import { toasts } from '../stores/ui.svelte';
  import { router, cpath } from '../router.svelte';

  type Stakeholder = Schemas['Stakeholder'];
  interface Props {
    cid: string;
    existing: Stakeholder[];
    edit?: Stakeholder | null;
    onclose: () => void;
    onsaved?: (s: Stakeholder) => void;
  }
  let { cid, existing, edit = null, onclose, onsaved }: Props = $props();

  const init = untrack(() => ({ name: edit?.name ?? '', kind: (edit?.kind ?? 'employee') as Schemas['StakeholderKind'], email: edit?.email ?? '', externalId: edit?.externalId ?? '' }));
  let f = $state({ ...init });
  let touched = $state<Record<string, boolean>>({});
  let submitted = $state(false);
  let saving = $state(false);
  let serverErr = $state<Record<string, string>>({});
  let formErr = $state<string | null>(null);
  let deleting = $state(false);

  const errs = $derived.by(() => {
    const e: Record<string, string> = {};
    if (!f.name.trim()) e.name = 'Enter a name.';
    else if (f.name.trim().length > 160) e.name = 'Keep the name under 160 characters.';
    if (f.email && !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(f.email.trim())) e.email = 'Enter an email like name@example.com, or leave it blank.';
    if (f.externalId.length > 64) e.externalId = 'Keep the external ID under 64 characters.';
    const dupe = existing.find((x) => x.externalId && x.externalId === f.externalId.trim() && x.id !== edit?.id);
    if (f.externalId.trim() && dupe) e.externalId = `External ID ${f.externalId.trim()} is already used by ${dupe.name}.`;
    return { ...e, ...serverErr };
  });
  const dupeWarn = $derived(
    f.name.trim() && existing.some((x) => x.name.toLowerCase() === f.name.trim().toLowerCase() && x.id !== edit?.id)
      ? `There’s already a stakeholder named ${f.name.trim()}. Save anyway if this is a different person or entity.`
      : null,
  );
  const show = (k: string) => ((touched[k] || submitted) && errs[k]) || null;
  const dirty = $derived(JSON.stringify(f) !== JSON.stringify(init));

  async function save() {
    submitted = true;
    if (Object.keys(errs).length) {
      document.querySelector<HTMLElement>('[data-drawer-body] [aria-invalid="true"]')?.focus();
      return;
    }
    saving = true;
    formErr = null;
    try {
      const body = { name: f.name.trim(), kind: f.kind, email: f.email.trim() || null, externalId: f.externalId.trim() || null };
      const s = edit
        ? await unwrap(api.PATCH('/companies/{companyId}/stakeholders/{stakeholderId}', { params: { path: { companyId: cid, stakeholderId: edit.id } }, body }))
        : await unwrap(api.POST('/companies/{companyId}/stakeholders', { params: { path: { companyId: cid } }, body }));
      invalidate(`stakeholders:${cid}`, `stakeholder:${cid}`, `captable:${cid}`);
      toasts.success(edit ? `Saved ${s.name}.` : `Added ${s.name}.`);
      if (onsaved) onsaved(s);
      else void router.navigate(cpath(cid, `/stakeholders/${s.id}`), { force: true });
    } catch (e) {
      if (e instanceof ApiError && e.status === 422) {
        const m: Record<string, string> = {};
        for (const x of e.errors) {
          const k = x.pointer.replace(/^\//, '');
          m[k] = x.code === 'external_id_taken' ? `External ID ${f.externalId.trim()} is already used by ${(x.params?.name as string) ?? 'another stakeholder'}.` : x.message;
        }
        serverErr = m;
      } else formErr = e instanceof ApiError ? problemText(e) : 'Couldn’t save.';
    } finally {
      saving = false;
    }
  }
  async function del() {
    if (!edit) return;
    deleting = true;
    try {
      await unwrap(api.DELETE('/companies/{companyId}/stakeholders/{stakeholderId}', { params: { path: { companyId: cid, stakeholderId: edit.id } } }));
      invalidate(`stakeholders:${cid}`);
      toasts.success(`Deleted ${edit.name}.`);
      void router.navigate(cpath(cid, '/stakeholders'), { force: true });
    } catch (e) {
      formErr = e instanceof ApiError && e.code === 'stakeholder_has_transactions' ? 'Stakeholders with ledger history can’t be deleted.' : 'Couldn’t delete.';
    } finally {
      deleting = false;
    }
  }
</script>

<Drawer title={edit ? `Edit ${edit.name}` : 'New stakeholder'} {dirty} {onclose} onsubmit={save}>
  <form class="grid gap-4" novalidate onsubmit={(e) => (e.preventDefault(), save())}>
    {#if formErr}<p class="banner banner-danger text-sm" role="alert">{formErr}</p>{/if}
    <TextInput id="sh-name" label="Name" required bind:value={f.name} error={show('name')} warning={dupeWarn} onblur={() => (touched.name = true)} oninput={() => (serverErr = {})} />
    <div>
      <span class="field-label" id="sh-kind-l">Type <span class="req">(required)</span></span>
      <Segmented
        label="Stakeholder type"
        bind:value={f.kind}
        options={[
          { value: 'founder', label: 'Founder' },
          { value: 'employee', label: 'Employee' },
          { value: 'advisor', label: 'Advisor' },
          { value: 'investor', label: 'Investor' },
          { value: 'entity', label: 'Entity' },
        ]}
      />
    </div>
    <TextInput id="sh-email" label="Email" type="email" bind:value={f.email} error={show('email')} onblur={() => (touched.email = true)} />
    <TextInput id="sh-ext" label="External ID" bind:value={f.externalId} error={show('externalId')} hint="Optional. Used to match rows when importing a CSV." onblur={() => (touched.externalId = true)} />
    {#if edit}
      <div class="mt-4 border-t border-border pt-4">
        <p class="caps-label">Danger zone</p>
        <div class="mt-2">
          <Button variant="danger" loading={deleting} disabledReason={edit.hasTransactions ? 'Stakeholders with ledger history can’t be deleted.' : null} onclick={del}>Delete stakeholder</Button>
          {#if edit.hasTransactions}<p class="field-hint">Stakeholders with ledger history can’t be deleted.</p>{/if}
        </div>
      </div>
    {/if}
  </form>
  {#snippet footer()}
    <Button onclick={onclose}>Cancel</Button>
    <Button variant="primary" loading={saving} loadingLabel="Saving…" kbd="⌘↵" onclick={save}>{edit ? 'Save changes' : 'Add stakeholder'}</Button>
  {/snippet}
</Drawer>
