<script lang="ts">
  import { untrack } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import { api, toApiError, unwrap, type ApiError, type Item, type ItemStatus as Status, type OptionLabel, type Schemas } from '../../lib/api/client';
  import { session } from '../../lib/session.svelte';
  import { dateTime, levelLabel, statusLabel } from '../../lib/format';
  import { toast } from '../../lib/toast.svelte';
  import { announce, modKey } from '../../lib/ui.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Drawer from '../../lib/components/Drawer.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import Kbd from '../../lib/components/Kbd.svelte';
  import Select from '../../lib/components/Select.svelte';
  import Skeleton from '../../lib/components/Skeleton.svelte';
  import Textarea from '../../lib/components/Textarea.svelte';
  import ItemStatusChip from '../../lib/components/ItemStatus.svelte';
  import EnemyPicker from './EnemyPicker.svelte';

  interface Props {
    open: boolean;
    itemId: number | null;
    onsaved: (it: Item) => void;
  }
  let { open = $bindable(), itemId, onsaved }: Props = $props();

  const LABELS: OptionLabel[] = ['A', 'B', 'C', 'D'];
  const NEXT: Record<Status, Status[]> = {
    draft: ['in_review', 'retired'],
    in_review: ['draft', 'approved', 'retired'],
    approved: ['in_review', 'retired'],
    retired: ['draft'],
  };

  type Draft = { stem: string; options: string[]; key: OptionLabel | ''; rationale: string; domain_id: number | ''; level: string; enemy_ids: number[] };
  const blank = (): Draft => ({ stem: '', options: ['', '', '', ''], key: '', rationale: '', domain_id: '', level: 'application', enemy_ids: [] });

  let item = $state<Item | null>(null);
  let draft = $state<Draft>(blank());
  let original = $state('');
  let loadState = $state<'loading' | 'error' | 'ready'>('ready');
  let saving = $state(false);
  let errors = $state<Record<string, string>>({});
  let confirmDiscard = $state(false);
  let toStatus = $state<Status | ''>('');
  let comment = $state('');
  let commentError = $state<string | null>(null);
  let moving = $state(false);
  const codes = new SvelteMap<number, string>();

  const isNew = $derived(itemId === null);
  const locked = $derived(!!item && (item.status === 'approved' || item.status === 'retired'));
  const enemiesLocked = $derived(!!item && item.status === 'retired');
  const dirty = $derived(JSON.stringify(draft) !== original);

  function fromItem(it: Item): Draft {
    return {
      stem: it.stem,
      options: LABELS.map((l) => it.options.find((o) => o.label === l)?.text ?? ''),
      key: it.key,
      rationale: it.rationale ?? '',
      domain_id: it.domain_id,
      level: it.level,
      enemy_ids: [...it.enemy_ids],
    };
  }
  function setItem(it: Item) {
    item = it;
    codes.set(it.id, it.code);
    draft = fromItem(it);
    original = JSON.stringify(draft);
    toStatus = '';
    comment = '';
    for (const e of it.enemy_ids) {
      if (!codes.has(e))
        unwrap(api.GET('/api/items/{itemId}', { params: { path: { itemId: e } } }))
          .then((x) => codes.set(e, x.code))
          .catch(() => {});
    }
  }

  async function load(id: number) {
    loadState = 'loading';
    try {
      setItem(await unwrap(api.GET('/api/items/{itemId}', { params: { path: { itemId: id } } })));
      loadState = 'ready';
    } catch {
      loadState = 'error';
    }
  }

  $effect(() => {
    if (!open) return;
    const id = itemId;
    untrack(() => reset(id));
  });
  function reset(itemId: number | null) {
    errors = {};
    confirmDiscard = false;
    if (itemId === null) {
      item = null;
      const d = blank();
      d.domain_id = session.blueprint?.domains[0]?.id ?? '';
      draft = d;
      original = JSON.stringify(draft);
      loadState = 'ready';
    } else if (item?.id !== itemId) {
      void load(itemId);
    }
  }

  function validate(): boolean {
    const e: Record<string, string> = {};
    if (!draft.stem.trim()) e.stem = 'Write the question stem.';
    draft.options.forEach((o, i) => {
      if (!o.trim()) e['opt' + i] = `Option ${LABELS[i]} is empty.`;
    });
    if (!draft.key) e.key = 'Choose the correct option.';
    if (draft.domain_id === '') e.domain = 'Choose a domain.';
    errors = e;
    return Object.keys(e).length === 0;
  }

  function content(): Schemas['ItemContent'] {
    return {
      domain_id: Number(draft.domain_id),
      level: draft.level as Schemas['CognitiveLevel'],
      stem: draft.stem.trim(),
      options: LABELS.map((l, i) => ({ label: l, text: draft.options[i].trim() })),
      key: draft.key as OptionLabel,
      rationale: draft.rationale.trim(),
      enemy_ids: draft.enemy_ids,
    };
  }

  async function save() {
    if (saving) return;
    if (!locked && !validate()) {
      announce('The item has fields that need attention.');
      return;
    }
    saving = true;
    try {
      let saved: Item;
      if (isNew) {
        // ItemCreate is `ItemContent & Record<string, never>` in the generated types; the body is ItemContent.
        saved = await unwrap(api.POST('/api/items', { body: content() as never }));
        toast.success(`Item ${saved.code} created.`);
      } else if (item) {
        const body: Schemas['ItemUpdate'] = locked ? { version: item.version, enemy_ids: draft.enemy_ids } : { version: item.version, ...content() };
        saved = await unwrap(api.PATCH('/api/items/{itemId}', { params: { path: { itemId: item.id } }, body }));
        toast.success(`Item ${saved.code} saved.`);
      } else return;
      setItem(saved);
      onsaved(saved);
    } catch (e) {
      handleError(toApiError(e), 'Could not save item.');
    } finally {
      saving = false;
    }
  }

  function handleError(err: ApiError, prefix: string) {
    if (err.code === 'version-conflict' && item) {
      toast.warning('This item was changed elsewhere. The latest version is loaded; reapply your edit.');
      void load(item.id);
    } else if (err.code === 'item-locked') {
      toast.error('Approved items are locked. Send the item back to review before editing its content.');
    } else if (err.code === 'invalid-transition') {
      toast.error(`${prefix} That status change is not allowed from ${statusLabel(item?.status ?? '')}.`);
    } else if (err.status === 422 && err.problem?.errors?.length) {
      const e: Record<string, string> = {};
      for (const f of err.problem.errors) e[f.field] = f.message;
      errors = e;
      toast.error(`${prefix} ${err.problem.detail ?? 'Some fields need attention.'}`);
    } else if (err.status === 0) {
      toast.error(`${prefix} The server did not respond. Try again.`);
    } else {
      toast.error(`${prefix} ${err.message}`);
    }
  }

  async function transition() {
    if (!item || !toStatus) return;
    if (!comment.trim()) {
      commentError = 'A comment is required for every status change.';
      return;
    }
    commentError = null;
    moving = true;
    try {
      const saved = await unwrap(
        api.POST('/api/items/{itemId}/transitions', { params: { path: { itemId: item.id } }, body: { to: toStatus, comment: comment.trim(), version: item.version } }),
      );
      const msg = `Item ${saved.code} moved to ${statusLabel(saved.status).toLowerCase()}.`;
      toast.success(msg);
      announce(msg);
      setItem(saved);
      onsaved(saved);
    } catch (e) {
      handleError(toApiError(e), 'Could not change status.');
    } finally {
      moving = false;
    }
  }

  function requestClose() {
    if (dirty && !confirmDiscard) {
      confirmDiscard = true;
      return;
    }
    open = false;
    confirmDiscard = false;
  }
  function discard() {
    draft = JSON.parse(original);
    confirmDiscard = false;
    open = false;
  }

  function onkeydown(e: KeyboardEvent) {
    if ((e.metaKey || e.ctrlKey) && e.key === 'Enter') {
      e.preventDefault();
      void save();
    }
  }
  function optionsKey(e: KeyboardEvent) {
    if (locked || e.metaKey || e.ctrlKey || e.altKey) return;
    const t = e.target as HTMLElement;
    // 1-4 set the key when focus is on an option's key radio (typing digits in text stays normal).
    if (t instanceof HTMLInputElement && t.type === 'radio' && ['1', '2', '3', '4'].includes(e.key)) {
      e.preventDefault();
      draft.key = LABELS[Number(e.key) - 1];
      document.getElementById(`key-${e.key}`)?.focus();
    }
  }
  const domainOptions = $derived((session.blueprint?.domains ?? []).map((d) => ({ value: d.id, label: d.name })));
  const levelOptions = $derived((session.blueprint?.levels ?? ['recall', 'application', 'analysis']).map((l) => ({ value: l, label: levelLabel(l) })));
</script>

<Drawer {open} title={isNew ? 'New item' : (item?.code ?? 'Item')} width={640} onclose={requestClose} testid="item-editor">
  {#snippet subtitle()}
    {#if item}<span class="flex items-center gap-2"><ItemStatusChip status={item.status} /> version {item.version} · updated {dateTime(item.updated_at)}</span>{:else}Draft item{/if}
  {/snippet}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div {onkeydown}>
    {#if loadState === 'loading'}
      <div class="flex flex-col gap-3" aria-busy="true"><Skeleton h={80} /><Skeleton h={32} /><Skeleton h={32} /><Skeleton h={32} /><Skeleton h={32} /></div>
    {:else if loadState === 'error'}
      <div role="alert" class="flex items-center gap-3 rounded-md border border-danger bg-danger-soft p-3 text-sm text-danger-fg">
        <span class="flex-1">Could not load this item. The server returned an error.</span>
        <Button size="sm" onclick={() => itemId !== null && load(itemId)}>Retry</Button>
      </div>
    {:else}
      <div class="flex flex-col gap-5">
        {#if locked}
          <p class="flex items-start gap-2 rounded-md border border-info-soft bg-info-soft px-3 py-2 text-sm text-info-fg">
            <Icon name="info" class="mt-0.5" />
            {item?.status === 'approved' ? 'Approved items are content-locked. Move the item to In review to edit its stem, options or key. Enemies stay editable.' : 'Retired items are read-only. Move to Draft to reuse.'}
          </p>
        {/if}
        <Textarea label="Stem" rows={4} bind:value={draft.stem} error={errors.stem} disabled={locked} data-autofocus />
        <fieldset class="flex flex-col gap-2" aria-describedby={errors.key ? 'key-err' : 'key-help'}>
          <legend class="mb-1 text-xs font-semibold text-fg">Options and key</legend>
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="flex flex-col gap-2" onkeydown={optionsKey}>
            {#each LABELS as l, i (l)}
              <div class="flex items-center gap-2">
                <input
                  type="radio"
                  name="key"
                  id="key-{i + 1}"
                  value={l}
                  bind:group={draft.key}
                  disabled={locked}
                  class="size-4 accent-[var(--accent)]"
                  aria-label="Option {l} is the key"
                />
                <label for="opt-{l}" class="num w-5 text-sm font-semibold {draft.key === l ? 'text-success-fg' : 'text-fg-muted'}">{l}</label>
                <input
                  id="opt-{l}"
                  type="text"
                  bind:value={draft.options[i]}
                  disabled={locked}
                  aria-invalid={errors['opt' + i] ? 'true' : undefined}
                  class="h-8 flex-1 rounded-md border bg-surface px-2.5 text-sm text-fg hover:border-border-strong focus:border-accent focus:shadow-[var(--focus-ring)] focus:outline-none disabled:opacity-60 {errors['opt' + i]
                    ? 'border-danger'
                    : draft.key === l
                      ? 'border-success'
                      : 'border-border'}"
                />
              </div>
            {/each}
          </div>
          {#if errors.key}<p id="key-err" class="text-xs text-danger-fg">{errors.key}</p>{:else}<p id="key-help" class="text-xs text-fg-muted">
              Select the key radio, or press <Kbd>1</Kbd>–<Kbd>4</Kbd> while a key radio is focused.
            </p>{/if}
        </fieldset>
        <Textarea label="Rationale" rows={2} bind:value={draft.rationale} disabled={locked} help="Why the key is correct. Never shown to candidates." />
        <div class="grid grid-cols-2 gap-3">
          <Select label="Domain" options={domainOptions} bind:value={draft.domain_id} disabled={locked} />
          <Select label="Cognitive level" options={levelOptions} bind:value={draft.level} disabled={locked} />
        </div>
        <EnemyPicker bind:value={draft.enemy_ids} {codes} selfId={item?.id ?? null} disabled={enemiesLocked} />

        {#if item}
          <section class="flex flex-col gap-3 rounded-md border border-border bg-bg p-3" aria-labelledby="tr-h">
            <h3 id="tr-h" class="caps">Status change</h3>
            <div class="grid grid-cols-[180px_1fr] gap-3">
              <Select
                label="Move to"
                options={NEXT[item.status].map((s) => ({ value: s, label: statusLabel(s) }))}
                placeholder="Choose status"
                bind:value={toStatus}
              />
              <Textarea label="Comment" rows={2} bind:value={comment} error={commentError} aria-required="true" placeholder="Why this change? Required." />
            </div>
            <div class="flex justify-end">
              <Button onclick={transition} loading={moving} disabled={!toStatus}>{toStatus ? `Move to ${statusLabel(toStatus).toLowerCase()}` : 'Move'}</Button>
            </div>
          </section>
          {#if item.history.length}
            <section aria-labelledby="hist-h">
              <h3 id="hist-h" class="caps mb-2">History</h3>
              <ol class="flex flex-col gap-2 border-l border-border pl-3">
                {#each item.history as h, i (i)}
                  <li class="text-sm">
                    <p class="text-fg"><span class="font-semibold">{h.actor_name}</span> moved {statusLabel(h.from_status).toLowerCase()} → {statusLabel(h.to_status).toLowerCase()}</p>
                    <p class="text-fg-muted">“{h.comment}” · {dateTime(h.created_at)}</p>
                  </li>
                {/each}
              </ol>
            </section>
          {/if}
        {/if}
      </div>
    {/if}
  </div>
  {#snippet footer()}
    {#if confirmDiscard}
      <p class="flex-1 text-sm font-semibold text-fg" role="alert">Discard changes?</p>
      <Button data-autofocus onclick={() => (confirmDiscard = false)}>Keep editing</Button>
      <Button variant="danger" onclick={discard}>Discard</Button>
    {:else}
      <span class="flex-1 text-xs text-fg-muted">{dirty ? 'Unsaved changes' : ''}</span>
      <Button variant="ghost" onclick={requestClose}>Cancel</Button>
      <Button variant="primary" onclick={save} loading={saving} disabled={loadState !== 'ready' || (!dirty && !isNew)}>
        {isNew ? 'Create item' : 'Save item'}<span class="ml-1 font-mono text-2xs opacity-80">{modKey}↵</span>
      </Button>
    {/if}
  {/snippet}
</Drawer>
