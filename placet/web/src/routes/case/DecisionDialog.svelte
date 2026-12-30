<script lang="ts">
  import type { CaseState } from './state.svelte';
  import { isConflict } from './state.svelte';
  import { api, ApiError, unwrap } from '../../lib/api/client';
  import { router } from '../../lib/router.svelte';
  import { toasts } from '../../lib/stores/toast.svelte';
  import { ACTION, ACTION_DONE } from '../../lib/labels';
  import Modal from '../../lib/components/Modal.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Textarea from '../../lib/components/Textarea.svelte';
  import StatusPill from '../../lib/components/StatusPill.svelte';

  let { s }: { s: CaseState } = $props();

  const FIELD = {
    approve: { label: 'Note (optional)', required: false, missing: '' },
    route_to_physician: { label: 'Note for the physician', required: true, missing: 'Write a note for the physician.' },
    request_info: { label: 'What the provider needs to send', required: true, missing: 'Describe what the provider needs to send.' },
    deny: { label: 'Rationale', required: true, missing: 'Write a rationale for the denial.' },
  } as const;

  let text = $state('');
  let picked = $state<string[]>([]);
  let error = $state<string | null>(null);
  let pickError = $state<string | null>(null);
  let busy = $state(false);

  const action = $derived(s.dialog);
  // Criteria the API currently reports as not met or not found (shown, never computed here).
  const unmet = $derived((s.evaluation?.criteria ?? []).filter((c) => c.status !== 'met'));

  $effect(() => {
    if (action) {
      text = '';
      error = null;
      pickError = null;
      picked = action === 'deny' ? unmet.filter((c) => c.status === 'not_met').map((c) => c.key) : [];
    }
  });

  function close() {
    if (!busy) s.dialog = null;
  }

  async function confirm() {
    const a = action;
    if (!a || busy) return;
    const f = FIELD[a];
    error = f.required && !text.trim() ? f.missing : null;
    pickError = a === 'deny' && picked.length === 0 ? 'Choose at least one unmet criterion.' : null;
    if (error || pickError) return;
    busy = true;
    try {
      await unwrap(
        api.POST('/api/cases/{caseId}/decisions', {
          params: { path: { caseId: s.id } },
          body: {
            action: a,
            version: s.version,
            note: a === 'deny' ? null : text.trim() || null,
            rationale: a === 'deny' ? text.trim() : null,
            ...(a === 'deny' ? { unmet_criterion_keys: picked } : {}),
          },
        }),
      );
      s.dialog = null;
      toasts.success(ACTION_DONE[a]);
      router.go('/');
    } catch (e) {
      if (isConflict(e, 'stale-version') || isConflict(e, 'case-decided')) {
        s.dialog = null;
        s.conflict = true;
      } else if (e instanceof ApiError && e.status === 422) {
        error = e.fieldErrors('note')[0] ?? e.fieldErrors('rationale')[0] ?? null;
        pickError = e.fieldErrors('unmet_criterion_keys')[0] ?? null;
        if (!error && !pickError) error = e.message;
      } else if (e instanceof ApiError && e.status === 403) {
        error = "Your role can't take this action on this case.";
      } else if (e instanceof ApiError && e.status === 409) {
        error = e.message;
      } else {
        error = "The decision wasn't saved. Try again.";
      }
    } finally {
      busy = false;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      void confirm();
    }
  }
</script>

<Modal open={action != null} title={action ? ACTION[action] : ''} onclose={close} width={520}>
  {#if action}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="flex flex-col gap-3 text-ink" {onkeydown}>
      {#if action === 'approve' && unmet.length}
        <p>{unmet.length} {unmet.length === 1 ? 'criterion is' : 'criteria are'} not met or not found.</p>
        <ul class="flex flex-col gap-2">
          {#each unmet as c (c.key)}
            <li class="flex items-center justify-between gap-3">
              <span><span class="num text-ink-3">{c.number}</span> {s.leafText.get(c.key)}</span>
              <StatusPill status={c.status} overridden={c.override != null} />
            </li>
          {/each}
        </ul>
      {/if}
      {#if action === 'deny'}
        <fieldset class="flex flex-col gap-2" aria-describedby={pickError ? 'deny-pick-err' : undefined}>
          <legend class="mb-1 text-xs text-ink-2">Unmet criteria cited in the rationale</legend>
          {#each unmet as c (c.key)}
            <label class="flex items-center gap-2">
              <input type="checkbox" value={c.key} bind:group={picked} class="h-4 w-4 accent-[var(--u-accent)]" />
              <span class="flex-1"><span class="num text-ink-3">{c.number}</span> {s.leafText.get(c.key)}</span>
              <StatusPill status={c.status} overridden={c.override != null} />
            </label>
          {:else}
            <p class="text-ink-2">Every criterion is met. A denial needs at least one unmet criterion.</p>
          {/each}
          {#if pickError}<p id="deny-pick-err" class="text-xs text-danger-ink">{pickError}</p>{/if}
        </fieldset>
      {/if}
      <Textarea label={FIELD[action].label} rows={action === 'deny' ? 5 : 3} bind:value={text} {error} required={FIELD[action].required} />
      {#if action === 'deny'}<p class="text-xs text-ink-2">The denial and rationale are recorded in the audit log.</p>{/if}
    </div>
  {/if}
  {#snippet footer()}
    <Button variant="ghost" onclick={close}>Cancel</Button>
    {#if action}
      <Button variant={action === 'deny' ? 'danger' : 'primary'} loading={busy} onclick={confirm}>{ACTION[action]}</Button>
    {/if}
  {/snippet}
</Modal>
