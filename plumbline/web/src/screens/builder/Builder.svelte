<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { api, toApiError, unwrap } from '../../lib/api/client';
  import { navigate } from '../../lib/router.svelte';
  import { session } from '../../lib/session.svelte';
  import { ago } from '../../lib/format';
  import { toast } from '../../lib/toast.svelte';
  import { announce, isTyping, modKey, ui } from '../../lib/ui.svelte';
  import Button from '../../lib/components/Button.svelte';
  import EmptyState from '../../lib/components/EmptyState.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import Input from '../../lib/components/Input.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import Skeleton from '../../lib/components/Skeleton.svelte';
  import StatusChip from '../../lib/components/StatusChip.svelte';
  import BankPane from './BankPane.svelte';
  import EvalPane from './EvalPane.svelte';
  import FormPane from './FormPane.svelte';
  import { BuilderState } from './builder.svelte';

  let { formId }: { formId: number | null } = $props();

  const b = new BuilderState();
  let phase = $state<'loading' | 'error' | 'empty' | 'ready'>('loading');
  let errorMsg = $state('');
  let dragId = $state<number | null>(null);
  let now = $state(Date.now());
  let pickerOpen = $state(false);
  let newOpen = $state(false);
  let newName = $state('');
  let creating = $state(false);
  let publishOpen = $state(false);
  let publishing = $state(false);
  let autofilling = $state(false);
  let bankPane = $state<ReturnType<typeof BankPane> | null>(null);
  let formPane = $state<ReturnType<typeof FormPane> | null>(null);
  let evalPane = $state<ReturnType<typeof EvalPane> | null>(null);

  async function load() {
    phase = 'loading';
    try {
      const [bp, forms] = await Promise.all([session.loadBlueprint(), unwrap(api.GET('/api/forms'))]);
      b.blueprint = bp;
      b.forms = forms;
      if (formId === null) {
        const pick = forms.find((f) => f.status === 'draft') ?? forms[0];
        if (pick) navigate(`/forms/${pick.id}`, { replace: true });
        else phase = 'empty';
        return;
      }
      const f = await unwrap(api.GET('/api/forms/{formId}', { params: { path: { formId } } }));
      b.setForm(f);
      phase = 'ready';
      void b.evaluate();
      void b.loadBank();
    } catch (e) {
      const err = toApiError(e);
      errorMsg = err.status === 404 ? 'This form does not exist. Pick another form.' : 'The server returned an error. Check that the API is running, then retry.';
      phase = 'error';
    }
  }
  onMount(() => {
    void load();
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });
  onDestroy(() => b.dispose());

  const count = $derived(b.ids.length);
  const publishBlockers = $derived.by(() => {
    const out: string[] = [];
    if (!b.evaluation) out.push('The draft has not been evaluated yet.');
    if (count !== b.length) out.push(`The form has ${count} of ${b.length} items.`);
    for (const v of b.blockers) out.push(v.message);
    if (b.evalError) out.push('The last evaluation failed. Retry it first.');
    return [...new Set(out)];
  });
  const canPublish = $derived(!b.locked && publishBlockers.length === 0 && !b.evaluating);

  async function autofill() {
    if (b.locked || autofilling) return;
    autofilling = true;
    await b.autofill();
    autofilling = false;
  }
  function requestPublish() {
    if (b.locked) return;
    if (!canPublish) {
      toast.warning(`Publish is off: ${publishBlockers.join(' ')}`);
      return;
    }
    publishOpen = true;
  }
  async function publish() {
    if (!b.form) return;
    publishing = true;
    try {
      if (b.saveState !== 'saved' && !(await b.save())) return;
      const f = await unwrap(api.POST('/api/forms/{formId}/publish', { params: { path: { formId: b.form.id } }, body: { version: b.form.version } }));
      b.setForm(f);
      b.forms = b.forms.map((x) => (x.id === f.id ? { ...x, status: f.status, published_at: f.published_at, version: f.version } : x));
      publishOpen = false;
      const msg = `Form published. ${f.items.length || count} items locked.`;
      toast.success(msg);
      announce(msg);
    } catch (e) {
      const err = toApiError(e);
      publishOpen = false;
      if (err.code === 'publish-blocked') {
        toast.error(`Publish blocked. ${(err.problem?.violations ?? []).map((v) => v.message).join(' ') || err.message}`);
        void b.evaluate();
      } else if (err.code === 'version-conflict') {
        toast.warning('This form was saved elsewhere. Reloaded the latest draft; review it and publish again.');
        void b.reload();
      } else toast.error(`Could not publish. ${err.status === 0 ? 'The server did not respond.' : err.message} Try again.`);
    } finally {
      publishing = false;
    }
  }
  async function createForm(e: SubmitEvent) {
    e.preventDefault();
    if (!newName.trim()) return;
    creating = true;
    try {
      const f = await unwrap(api.POST('/api/forms', { body: { name: newName.trim() } }));
      newOpen = false;
      newName = '';
      toast.success(`Draft ${f.name} created.`);
      navigate(`/forms/${f.id}`);
    } catch (e2) {
      toast.error(`Could not create the form. ${toApiError(e2).message}`);
    } finally {
      creating = false;
    }
  }

  function focusItem(id: number) {
    if (b.idSet.has(id)) formPane?.focusRow(id);
    else {
      const it = b.items.get(id);
      toast.info(`${it?.code ?? 'That item'} is not on the form.`);
    }
  }

  const panes = ['bank', 'form', 'eval'] as const;
  function focusPane(i: number) {
    const p = panes[(i + panes.length) % panes.length];
    if (p === 'bank') bankPane?.focus();
    else if (p === 'form') formPane?.focus();
    else evalPane?.focus();
  }
  function currentPane(): number {
    const el = document.activeElement?.closest('[data-pane]');
    return el ? panes.indexOf(el.getAttribute('data-pane') as (typeof panes)[number]) : -1;
  }

  function onKey(e: KeyboardEvent) {
    if (phase !== 'ready' || ui.overlays > 0) return;
    if ((e.metaKey || e.ctrlKey) && e.shiftKey && e.key.toLowerCase() === 'p') {
      e.preventDefault();
      requestPublish();
      return;
    }
    if (e.defaultPrevented || isTyping(e) || e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === 'A' && e.shiftKey) {
      e.preventDefault();
      void autofill();
    } else if (e.key === 'u') {
      e.preventDefault();
      b.undo();
    } else if (e.key === '[' || e.key === ']') {
      e.preventDefault();
      focusPane(currentPane() + (e.key === ']' ? 1 : -1));
    } else if ((e.key === 'j' || e.key === 'k' || e.key === 'a') && currentPane() === -1) {
      e.preventDefault();
      bankPane?.focus();
    }
  }

  const saveText = $derived(
    b.locked
      ? `Published ${b.form?.published_at ? new Date(b.form.published_at).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' }) : ''}`
      : b.saveState === 'saving'
        ? 'Saving...'
        : b.saveState === 'pending'
          ? 'Unsaved changes'
          : b.saveState === 'error'
            ? 'Not saved'
            : `Saved ${ago(b.savedAt, now)}`,
  );
</script>

<svelte:window onkeydown={onKey} />

{#if phase === 'empty'}
  <EmptyState title="No forms yet" body="Create a draft form from your blueprint, then add items from the bank.">
    {#snippet action()}<Button variant="primary" icon="plus" onclick={() => (newOpen = true)}>New form</Button>{/snippet}
  </EmptyState>
{:else if phase === 'error'}
  <EmptyState tone="error" title="Could not load the form builder" body={errorMsg}>
    {#snippet action()}<div class="flex gap-2"><Button onclick={load}>Retry</Button><Button variant="ghost" onclick={() => navigate('/forms')}>All forms</Button></div>{/snippet}
  </EmptyState>
{:else}
  <div class="flex h-full flex-col" data-testid="builder">
    <div class="flex min-h-[64px] shrink-0 items-center gap-3 border-b border-border bg-surface px-4">
      {#if phase === 'loading' || !b.form}
        <Skeleton w="200px" h={22} />
      {:else}
        <div class="relative">
          <button
            type="button"
            class="flex items-center gap-1.5 rounded-md px-1 py-1 font-display text-xl font-semibold text-fg hover:bg-surface-2"
            aria-haspopup="menu"
            aria-expanded={pickerOpen}
            aria-label="Form: {b.form.name}. Change form"
            onclick={() => (pickerOpen = !pickerOpen)}
          >
            <h1>{b.form.name}</h1>
            <Icon name="chevronDown" class="text-fg-muted" />
          </button>
          {#if pickerOpen}
            <div class="absolute top-11 left-0 z-30 w-72 rounded-md border border-border bg-surface p-1 shadow-md" role="menu" aria-label="Forms" tabindex="-1" onkeydown={(e) => e.key === 'Escape' && (pickerOpen = false)}>
              {#each b.forms as f (f.id)}
                <a
                  role="menuitem"
                  href="/forms/{f.id}"
                  onclick={() => (pickerOpen = false)}
                  class="flex h-9 items-center gap-2 rounded-sm px-2.5 text-sm hover:bg-surface-2 {f.id === b.form.id ? 'bg-accent-soft' : ''}"
                >
                  <span class="flex-1 truncate font-medium text-fg">{f.name}</span>
                  <span class="num text-xs text-fg-muted">{f.item_count}/{f.length}</span>
                  <StatusChip tone={f.status === 'published' ? 'success' : 'neutral'}>{f.status === 'published' ? 'Published' : 'Draft'}</StatusChip>
                </a>
              {/each}
              <div class="my-1 h-px bg-border"></div>
              <button
                type="button"
                role="menuitem"
                class="flex h-9 w-full items-center gap-2 rounded-sm px-2.5 text-sm font-semibold text-accent-fg hover:bg-accent-soft"
                onclick={() => {
                  pickerOpen = false;
                  newOpen = true;
                }}><Icon name="plus" />New form</button
              >
            </div>
          {/if}
        </div>
        <StatusChip tone={b.locked ? 'success' : 'neutral'} icon={b.locked ? 'check' : null}>{b.locked ? 'Published' : 'Draft'}</StatusChip>
        <span class="text-sm {b.saveState === 'error' ? 'text-danger-fg' : 'text-fg-muted'}" aria-live="polite" data-testid="save-status">{saveText}</span>
        {#if b.saveState === 'error'}<Button size="sm" variant="ghost" onclick={() => b.save()}>Retry save</Button>{/if}
        <div class="ml-auto flex items-center gap-3">
          <span class="text-base text-fg-muted" data-testid="item-count"
            ><span class="num font-semibold {count === b.length ? 'text-fg' : 'text-warning-fg'}">{count} / {b.length}</span> items</span
          >
          {#if !b.locked}
            {#if b.undoStack.length}<Button variant="ghost" icon="undo" kbd="u" onclick={() => b.undo()}>Undo</Button>{/if}
            <Button variant="secondary" size="lg" kbd="⇧A" loading={autofilling} onclick={autofill} aria-keyshortcuts="Shift+A">Auto-fill</Button>
            <Button
              variant="primary"
              size="lg"
              aria-disabled={!canPublish}
              class={canPublish ? '' : '!cursor-not-allowed !bg-surface-3 !text-fg-muted'}
              title={canPublish ? `Publish form (${modKey}+Shift+P)` : 'Publish is off: ' + publishBlockers.join(' ')}
              aria-keyshortcuts="Control+Shift+P Meta+Shift+P"
              onclick={requestPublish}>Publish form</Button
            >
          {:else}
            <Button variant="secondary" icon="arrowRight" onclick={() => navigate(`/results/${b.form?.id}`)}>View results</Button>
          {/if}
        </div>
      {/if}
    </div>
    <p class="hidden border-b border-border bg-warning-soft px-4 py-2 text-sm text-warning-fg max-[1099px]:block">Use a wider screen for the form builder. It needs at least 1100 pixels for its three panes.</p>
    <div class="grid min-h-0 flex-1 grid-cols-[340px_minmax(0,1fr)_380px]">
      <BankPane bind:this={bankPane} {b} ondragitem={(id) => (dragId = id)} />
      <FormPane bind:this={formPane} {b} {dragId} ondragitem={(id) => (dragId = id)} loading={phase === 'loading'} />
      <EvalPane bind:this={evalPane} {b} {now} onfocusitem={focusItem} />
    </div>
  </div>
{/if}

<Modal open={publishOpen} title="Publish {b.form?.name ?? 'form'}?" onclose={() => (publishOpen = false)}>
  Publishing locks all {count} items and the cut score of {b.cut}. A published form can never be edited.
  {#snippet actions()}
    <Button data-autofocus onclick={() => (publishOpen = false)}>Cancel</Button>
    <Button variant="primary" loading={publishing} onclick={publish}>Publish form</Button>
  {/snippet}
</Modal>

<Modal open={newOpen} title="New form" onclose={() => (newOpen = false)}>
  <form id="new-form" onsubmit={createForm} class="pt-1">
    <p class="mb-3">The draft uses the blueprint's length ({session.blueprint?.form_length ?? 60} items) and default cut score ({session.blueprint?.default_cut_score ?? 42}).</p>
    <Input label="Form name" bind:value={newName} placeholder="Form D" required data-autofocus />
  </form>
  {#snippet actions()}
    <Button onclick={() => (newOpen = false)}>Cancel</Button>
    <Button variant="primary" type="submit" form="new-form" loading={creating} disabled={!newName.trim()}>Create draft</Button>
  {/snippet}
</Modal>
