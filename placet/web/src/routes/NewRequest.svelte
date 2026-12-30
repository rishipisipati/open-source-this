<script lang="ts">
  import { api, ApiError, unwrap } from '../lib/api/client';
  import type { PolicySummary, Sex, Urgency } from '../lib/api/types';
  import { router } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import Button from '../lib/components/Button.svelte';
  import Input from '../lib/components/Input.svelte';
  import Select from '../lib/components/Select.svelte';
  import Textarea from '../lib/components/Textarea.svelte';
  import { SEX, URGENCY } from '../lib/labels';

  let { open, onclose }: { open: boolean; onclose: () => void } = $props();

  let memberId = $state('');
  let age = $state('');
  let sex = $state<Sex>('F');
  let policyId = $state('');
  let cpt = $state('');
  let icd = $state('');
  let urgency = $state<Urgency>('standard');
  let note = $state('');
  let busy = $state(false);
  let errors = $state<Record<string, string>>({});
  let formError = $state<string | null>(null);
  let policies = $state<PolicySummary[]>([]);
  let policiesFailed = $state(false);

  $effect(() => {
    if (open && policies.length === 0) {
      unwrap(api.GET('/api/policies'))
        .then((p) => (policies = p))
        .catch(() => (policiesFailed = true));
    }
  });

  const policyOptions = $derived([
    { value: '', label: 'Match by CPT code' },
    ...policies.map((p) => ({ value: String(p.id), label: p.name })),
  ]);

  function codes(s: string): string[] {
    return s
      .split(/[\s,;]+/)
      .map((c) => c.trim().toUpperCase())
      .filter(Boolean);
  }

  function reset() {
    memberId = age = cpt = icd = note = policyId = '';
    sex = 'F';
    urgency = 'standard';
    errors = {};
    formError = null;
  }

  function close() {
    if (busy) return;
    onclose();
  }

  // Field-path -> field name for 422 problems.
  function fieldOf(path: string): string {
    if (path.startsWith('documents')) return 'note';
    if (path.startsWith('cpt_codes')) return 'cpt';
    if (path.startsWith('icd10_codes')) return 'icd';
    if (path.startsWith('member_id')) return 'memberId';
    if (path.startsWith('policy_id')) return 'policyId';
    return path;
  }

  async function submit() {
    if (busy) return;
    const e: Record<string, string> = {};
    if (!/^M-\d{6}$/.test(memberId.trim())) e.memberId = 'Enter a member ID like M-482913.';
    const ageN = Number(age);
    if (age.trim() === '' || !Number.isInteger(ageN) || ageN < 0 || ageN > 120) e.age = 'Enter an age from 0 to 120.';
    if (codes(cpt).length === 0) e.cpt = 'Enter at least one CPT code.';
    if (codes(icd).length === 0) e.icd = 'Enter at least one ICD-10 code.';
    if (!note.trim()) e.note = 'Paste a clinical note.';
    errors = e;
    formError = null;
    if (Object.keys(e).length) return;
    busy = true;
    try {
      const created = await unwrap(
        api.POST('/api/cases', {
          body: {
            member_id: memberId.trim(),
            age: ageN,
            sex,
            urgency,
            cpt_codes: codes(cpt),
            icd10_codes: codes(icd),
            policy_id: policyId ? Number(policyId) : null,
            documents: [{ kind: 'progress_note', text: note }],
          },
        }),
      );
      toasts.success('Request created');
      reset();
      onclose();
      router.go(`/cases/${created.id}`);
    } catch (err) {
      if (err instanceof ApiError && err.status === 422 && err.problem?.errors) {
        const fe: Record<string, string> = {};
        for (const [k, v] of Object.entries(err.problem.errors)) fe[fieldOf(k)] ??= v[0] ?? '';
        errors = fe;
        formError = fe.policyId ?? null;
        if (Object.keys(fe).some((k) => !['memberId', 'age', 'cpt', 'icd', 'note', 'policyId'].includes(k))) {
          formError = "The request wasn't created.";
        }
      } else {
        formError = "The request wasn't created.";
      }
    } finally {
      busy = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      void submit();
    }
  }
</script>

<Modal {open} title="New request" onclose={close} width={560}>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <form
    class="mt-2 grid grid-cols-12 gap-3 text-ink"
    novalidate
    {onkeydown}
    onsubmit={(e) => {
      e.preventDefault();
      void submit();
    }}
  >
    <Input class="col-span-4" label="Member ID" bind:value={memberId} error={errors.memberId} autocomplete="off" spellcheck="false" />
    <Input class="col-span-2" label="Age" inputmode="numeric" bind:value={age} error={errors.age} />
    <Select
      class="col-span-3"
      label="Sex"
      options={(['F', 'M', 'U'] as const).map((v) => ({ value: v, label: SEX[v] }))}
      bind:value={sex}
    />
    <Select
      class="col-span-3"
      label="Urgency"
      options={(['standard', 'expedited'] as const).map((v) => ({ value: v, label: URGENCY[v] }))}
      bind:value={urgency}
    />
    <Select class="col-span-4" label="Policy" options={policyOptions} bind:value={policyId} />
    <Input class="col-span-4" label="CPT codes" bind:value={cpt} error={errors.cpt} autocomplete="off" spellcheck="false" />
    <Input class="col-span-4" label="ICD-10 codes" bind:value={icd} error={errors.icd} autocomplete="off" spellcheck="false" />
    <Textarea
      class="col-span-12"
      label="Clinical note"
      rows={10}
      bind:value={note}
      error={errors.note}
      helper="Use synthetic or anonymized text only."
    />
    {#if policiesFailed}<p class="col-span-12 text-xs text-ink-2">Policies didn't load. Placet will match one by CPT code.</p>{/if}
    {#if formError}<p role="alert" class="col-span-6 rounded-sm bg-danger-soft px-3 py-2 text-xs text-danger-ink">{formError}</p>{/if}
  </form>
  {#snippet footer()}
    <Button variant="ghost" onclick={close}>Cancel</Button>
    <Button variant="primary" loading={busy} onclick={submit}>Create request</Button>
  {/snippet}
</Modal>
