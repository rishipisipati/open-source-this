<script lang="ts">
  import { api, unwrap, ApiError } from '../api/client';
  import { session } from '../state/session.svelte';
  import { ui } from '../state/ui.svelte';
  import { toasts } from '../state/toasts.svelte';
  import { dateInputFromNow, dateInputToIso, shortDate } from '../format';
  import Drawer from './Drawer.svelte';
  import Button from './Button.svelte';
  import OwnerOptions from './OwnerOptions.svelte';

  const t = $derived(ui.quarantine);
  let owner = $state('');
  let reason = $state('');
  let expires = $state(dateInputFromNow(14));
  let busy = $state(false);
  let submitted = $state(false);
  let formError = $state<string | null>(null);

  $effect(() => {
    if (t) {
      owner = t.owner ?? '';
      reason = '';
      expires = dateInputFromNow(14);
      submitted = false;
      formError = null;
    }
  });

  const ownerErr = $derived(submitted && !owner.trim() ? 'Owner is required.' : null);
  const reasonErr = $derived(
    submitted && !reason.trim()
      ? 'Reason is required.'
      : reason.length > 140
        ? 'Keep it under 140 characters.'
        : null,
  );
  const maxDate = dateInputFromNow(90);
  const minDate = dateInputFromNow(1);
  const expiresErr = $derived(
    submitted && (!expires || expires < minDate || expires > maxDate)
      ? 'Pick a date within the next 90 days.'
      : null,
  );

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    submitted = true;
    if (!t || ownerErr || reasonErr || expiresErr || !owner.trim() || !reason.trim()) return;
    busy = true;
    formError = null;
    try {
      const res = await unwrap(
        api.POST('/api/v1/projects/{p}/quarantines', {
          params: { path: { p: session.slug } },
          body: {
            test_ids: t.ids,
            owner: owner.trim(),
            reason: reason.trim(),
            expires_at: dateInputToIso(expires),
          },
        }),
      );
      const until = shortDate(res.items[0]?.expires_at ?? dateInputToIso(expires));
      toasts.push(`Quarantined ${t.label} until ${until}. Owner: ${owner.trim()}.`);
      const done = t.onDone;
      ui.quarantine = null;
      done?.();
    } catch (err) {
      formError =
        err instanceof ApiError && err.status === 409
          ? (err.problem?.detail ?? 'Already quarantined. Extend it instead.')
          : err instanceof ApiError && err.problem?.detail
            ? err.problem.detail
            : "Couldn't quarantine. The API didn't answer; retry.";
    } finally {
      busy = false;
    }
  }
</script>

<Drawer open={t != null} title="Quarantine {t?.label ?? ''}" onclose={() => (ui.quarantine = null)}>
  {#snippet subtitle()}It may fail without blocking merges until the expiry. Then it blocks again.{/snippet}
  <form id="q-form" class="space-y-4" onsubmit={submit} novalidate>
    <div class="field">
      <label for="q-owner">Owner</label>
      <input
        id="q-owner"
        class="input"
        list="owner-options"
        bind:value={owner}
        autocomplete="off"
        data-autofocus
        aria-invalid={ownerErr ? 'true' : undefined}
        aria-describedby="q-owner-h"
      />
      <OwnerOptions />
      <span id="q-owner-h" class={ownerErr ? 'err' : 'help'}>
        {ownerErr ?? 'Person or team who will fix it.'}
      </span>
    </div>
    <div class="field">
      <label for="q-reason">Reason</label>
      <textarea
        id="q-reason"
        class="input"
        maxlength="140"
        bind:value={reason}
        aria-invalid={reasonErr ? 'true' : undefined}
        aria-describedby="q-reason-h"></textarea>
      <span id="q-reason-h" class={reasonErr ? 'err' : 'help'}>{reasonErr ?? `${reason.length}/140`}</span>
    </div>
    <div class="field">
      <label for="q-exp">Expires</label>
      <input
        id="q-exp"
        type="date"
        class="input"
        min={minDate}
        max={maxDate}
        bind:value={expires}
        aria-invalid={expiresErr ? 'true' : undefined}
        aria-describedby="q-exp-h"
      />
      <div class="flex gap-2">
        {#each [7, 14, 30] as d (d)}
          <button
            type="button"
            class="btn btn-secondary btn-sm"
            onclick={() => (expires = dateInputFromNow(d))}
          >
            {d}d
          </button>
        {/each}
      </div>
      <span id="q-exp-h" class={expiresErr ? 'err' : 'help'}>
        {expiresErr ?? 'Default 14 days, at most 90.'}
      </span>
    </div>
    {#if formError}<p class="err" role="alert">{formError}</p>{/if}
  </form>
  {#snippet footer()}
    <Button variant="primary" type="submit" form="q-form" loading={busy}>Quarantine</Button>
    <Button variant="ghost" onclick={() => (ui.quarantine = null)}>Cancel</Button>
  {/snippet}
</Drawer>
