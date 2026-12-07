<script lang="ts">
  import { api, unwrap, ApiError } from '../api/client';
  import { session } from '../state/session.svelte';
  import { toasts } from '../state/toasts.svelte';
  import { dateInputFromNow, dateInputToIso, shortDate, toDateInput } from '../format';
  import Drawer from './Drawer.svelte';
  import Button from './Button.svelte';

  let {
    open,
    ids,
    label,
    current,
    onclose,
    ondone,
  }: {
    open: boolean;
    ids: number[];
    label: string;
    /** Current expiries, for the Undo restore. */
    current: { id: number; expires_at: string }[];
    onclose: () => void;
    ondone: () => void;
  } = $props();

  let expires = $state(dateInputFromNow(14));
  let reason = $state('');
  let busy = $state(false);
  let formError = $state<string | null>(null);
  $effect(() => {
    if (open) {
      const latest = Math.max(Date.now(), ...current.map((c) => new Date(c.expires_at).getTime()));
      const d = new Date(latest + 7 * 86_400_000);
      const max = dateInputFromNow(90);
      expires = toDateInput(d) > max ? max : toDateInput(d);
      reason = '';
      formError = null;
    }
  });
  const minDate = dateInputFromNow(1);
  const maxDate = dateInputFromNow(90);
  /** Preset: current expiry (or today, if already past) plus d days, capped at the 90-day limit. */
  function fromBase(d: number): string {
    const base = Math.max(Date.now(), ...current.map((c) => new Date(c.expires_at).getTime()));
    const v = toDateInput(new Date(base + d * 86_400_000));
    return v > maxDate ? maxDate : v;
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!expires || expires < minDate || expires > maxDate) {
      formError = 'Pick a date within the next 90 days.';
      return;
    }
    busy = true;
    formError = null;
    const before = current.filter((c) => new Date(c.expires_at).getTime() > Date.now() + 60_000);
    try {
      await unwrap(
        api.POST('/api/v1/projects/{p}/quarantines/extend', {
          params: { path: { p: session.slug } },
          body: {
            ids,
            expires_at: dateInputToIso(expires),
            ...(reason.trim() ? { reason: reason.trim() } : {}),
          },
        }),
      );
      const canUndo =
        before.length === ids.length && before.every((b) => b.expires_at === before[0].expires_at);
      toasts.push(`Extended until ${shortDate(dateInputToIso(expires))}.`, {
        undo: canUndo
          ? async () => {
              try {
                await unwrap(
                  api.POST('/api/v1/projects/{p}/quarantines/extend', {
                    params: { path: { p: session.slug } },
                    body: { ids, expires_at: before[0].expires_at },
                  }),
                );
                toasts.push(`Restored expiry ${shortDate(before[0].expires_at)}.`);
                ondone();
              } catch {
                toasts.error("Couldn't undo the extension.");
              }
            }
          : undefined,
      });
      ondone();
      onclose();
    } catch (err) {
      formError =
        err instanceof ApiError && err.problem?.detail ? err.problem.detail : "Couldn't extend. Retry.";
    } finally {
      busy = false;
    }
  }
</script>

<Drawer {open} title="Extend {label}" {onclose}>
  {#snippet subtitle()}A new expiry keeps it off the critical path a little longer. Say why.{/snippet}
  <form id="x-form" class="space-y-4" onsubmit={submit} novalidate>
    <div class="field">
      <label for="x-exp">New expiry</label>
      <input
        id="x-exp"
        type="date"
        class="input"
        min={minDate}
        max={maxDate}
        bind:value={expires}
        data-autofocus
      />
      <div class="flex gap-2">
        {#each [7, 14, 30] as d (d)}
          <button type="button" class="btn btn-secondary btn-sm" onclick={() => (expires = fromBase(d))}>
            +{d}d
          </button>
        {/each}
      </div>
    </div>
    <div class="field">
      <label for="x-reason">Reason <span class="text-muted">(optional)</span></label>
      <textarea id="x-reason" class="input" maxlength="140" bind:value={reason} aria-describedby="x-reason-h"
      ></textarea>
      <span id="x-reason-h" class="help">{reason.length}/140</span>
    </div>
    {#if formError}<p class="err" role="alert">{formError}</p>{/if}
  </form>
  {#snippet footer()}
    <Button variant="primary" type="submit" form="x-form" loading={busy}>Extend</Button>
    <Button variant="ghost" onclick={onclose}>Cancel</Button>
  {/snippet}
</Drawer>
