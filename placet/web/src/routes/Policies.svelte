<script lang="ts">
  import { onMount } from 'svelte';
  import { api, ApiError, reason, unwrap } from '../lib/api/client';
  import type { CriteriaGroup, CriteriaNode, PolicyDetail, PolicySummary, Replay } from '../lib/api/types';
  import { router, link } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { CASE_STATUS, RECOMMENDATION } from '../lib/labels';
  import { dateTime } from '../lib/format';
  import Button from '../lib/components/Button.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Glyph from '../lib/components/Glyph.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import ConfirmDialog from '../lib/components/ConfirmDialog.svelte';
  import TreeEditor, { type EditorCtx } from './policy/TreeEditor.svelte';
  import TreeView from './policy/TreeView.svelte';
  import { isConflict } from './case/state.svelte';

  let policies = $state<PolicySummary[] | null>(null);
  let listError = $state<string | null>(null);
  let detail = $state<PolicyDetail | null>(null);
  let detailLoading = $state(false);
  let detailError = $state<string | null>(null);

  let tree = $state<CriteriaGroup | null>(null);
  let savedJson = $state('');
  let serverErrors = $state<Record<string, string>>({});
  let localErrors = $state<Record<string, string>>({});
  let formError = $state<string | null>(null);

  let replay = $state<Replay | null>(null);
  let replayBusy = $state(false);
  let replayError = $state(false);
  let openTransition = $state<number | null>(null);

  let busy = $state<'create' | 'save' | 'delete' | 'publish' | null>(null);
  let confirmPublish = $state(false);
  let confirmDelete = $state(false);

  const selectedId = $derived(Number(router.query.get('id')) || policies?.[0]?.id || 0);
  const draft = $derived(detail?.draft ?? null);
  const editing = $derived(Boolean(detail?.can_edit && draft && tree));
  const dirty = $derived(editing && JSON.stringify(tree) !== savedJson);

  // Structural checks the editor can show inline before the API sees them.
  function structural(node: CriteriaNode, path: string, out: Record<string, string>) {
    if (node.type === 'group') {
      node.children.forEach((c, i) => structural(c, `${path}.children[${i}]`, out));
      return;
    }
    if (!node.text.trim()) out[`${path}.text`] = 'Enter the criterion text.';
    const m = node.matcher;
    if (m.kind === 'code' && m.prefixes.length === 0) out[`${path}.matcher.prefixes`] = 'Enter at least one code prefix.';
    if (m.kind === 'number' && m.labels.length === 0) out[`${path}.matcher.labels`] = 'Enter at least one label.';
    if ((m.kind === 'phrase' || m.kind === 'duration' || m.kind === 'recency') && m.phrases.length === 0) {
      out[`${path}.matcher.phrases`] = 'Enter at least one phrase.';
    }
  }
  const structuralErrors = $derived.by(() => {
    const out: Record<string, string> = {};
    if (tree) structural(tree, 'tree', out);
    return out;
  });
  const errors = $derived({ ...serverErrors, ...structuralErrors, ...localErrors });
  const valid = $derived(Object.keys(structuralErrors).length === 0 && Object.keys(localErrors).length === 0);

  let keySeq = 0;
  function allKeys(n: CriteriaNode, out: Set<string>) {
    out.add(n.key);
    if (n.type === 'group') n.children.forEach((c) => allKeys(c, out));
  }
  const ctx: EditorCtx = {
    get errors() {
      return errors;
    },
    setLocal(path, msg) {
      const next = { ...localErrors };
      if (msg) next[path] = msg;
      else delete next[path];
      localErrors = next;
      if (serverErrors[path]) {
        const s = { ...serverErrors };
        delete s[path];
        serverErrors = s;
      }
    },
    newKey() {
      const used = new Set<string>();
      if (tree) allKeys(tree, used);
      let k = '';
      do k = `new-${Date.now().toString(36)}-${++keySeq}`;
      while (used.has(k));
      return k;
    },
  };

  async function loadList() {
    listError = null;
    try {
      policies = await unwrap(api.GET('/api/policies'));
    } catch (e) {
      listError = reason(e);
    }
  }

  let detailSeq = 0;
  async function loadDetail(id: number) {
    const my = ++detailSeq;
    detailLoading = true;
    detailError = null;
    try {
      const d = await unwrap(api.GET('/api/policies/{policyId}', { params: { path: { policyId: id } } }));
      if (my !== detailSeq) return;
      setDetail(d);
    } catch (e) {
      if (my === detailSeq) detailError = reason(e);
    } finally {
      if (my === detailSeq) detailLoading = false;
    }
  }

  function setDetail(d: PolicyDetail) {
    detail = d;
    serverErrors = {};
    localErrors = {};
    formError = null;
    replay = null;
    replayError = false;
    openTransition = null;
    if (d.draft && d.can_edit) {
      tree = structuredClone(d.draft.tree);
      savedJson = JSON.stringify(tree);
    } else {
      tree = null;
      savedJson = '';
    }
  }

  $effect(() => {
    const id = selectedId;
    if (id) void loadDetail(id);
  });

  // Live replay of the (unsaved) draft tree: debounced, stale responses dropped.
  let replayTimer: ReturnType<typeof setTimeout> | undefined;
  let replaySeq = 0;
  let replayAbort: AbortController | null = null;
  $effect(() => {
    const json = editing && tree ? JSON.stringify(tree) : null;
    const ok = valid;
    const id = detail?.id;
    clearTimeout(replayTimer);
    if (!json || !ok || !id) return;
    replayTimer = setTimeout(() => void runReplay(id, json), 400);
  });

  async function runReplay(id: number, json: string) {
    const my = ++replaySeq;
    replayAbort?.abort();
    replayAbort = new AbortController();
    replayBusy = true;
    replayError = false;
    try {
      const r = await unwrap(
        api.POST('/api/policies/{policyId}/draft/replay', {
          params: { path: { policyId: id } },
          body: { tree: JSON.parse(json) as CriteriaGroup },
          signal: replayAbort.signal,
        }),
      );
      if (my === replaySeq) replay = r;
    } catch (e) {
      if (my !== replaySeq) return;
      if (e instanceof ApiError && e.status === 422 && e.problem?.errors) {
        serverErrors = Object.fromEntries(Object.entries(e.problem.errors).map(([k, v]) => [k, v[0] ?? '']));
      } else replayError = true;
    } finally {
      if (my === replaySeq) replayBusy = false;
    }
  }

  function select(id: number) {
    router.setQuery({ id: String(id) });
  }

  async function createDraft() {
    if (!detail || busy) return;
    busy = 'create';
    try {
      await unwrap(api.POST('/api/policies/{policyId}/draft', { params: { path: { policyId: detail.id } } }));
      await loadDetail(detail.id);
      void loadList();
    } catch (e) {
      if (isConflict(e, 'draft-exists')) await loadDetail(detail.id);
      else toasts.error("The draft wasn't created. Try again.");
    } finally {
      busy = null;
    }
  }

  function applyValidation(e: ApiError) {
    const errs = e.problem?.errors ?? {};
    serverErrors = Object.fromEntries(Object.entries(errs).map(([k, v]) => [k, v[0] ?? '']));
    const keys = Object.keys(serverErrors);
    formError = keys.length && keys.every((k) => k.startsWith('tree')) ? 'Fix the highlighted fields.' : e.message;
  }

  async function save(): Promise<boolean> {
    if (!detail || !draft || !tree || busy) return false;
    if (!valid) {
      formError = 'Fix the highlighted fields.';
      return false;
    }
    busy = 'save';
    formError = null;
    try {
      const v = await unwrap(
        api.PUT('/api/policies/{policyId}/draft', {
          params: { path: { policyId: detail.id } },
          body: { revision: draft.revision, tree: $state.snapshot(tree) as CriteriaGroup },
        }),
      );
      detail.draft = v;
      savedJson = JSON.stringify(tree);
      serverErrors = {};
      toasts.success('Draft saved');
      return true;
    } catch (e) {
      if (isConflict(e, 'stale-revision')) {
        toasts.error('Someone else saved this draft. Reload to see their changes.', {
          label: 'Reload',
          run: () => detail && void loadDetail(detail.id),
        });
      } else if (e instanceof ApiError && e.status === 422) applyValidation(e);
      else toasts.error("The draft wasn't saved. Try again.");
      return false;
    } finally {
      busy = null;
    }
  }

  async function deleteDraft() {
    if (!detail) return;
    busy = 'delete';
    try {
      await unwrap(api.DELETE('/api/policies/{policyId}/draft', { params: { path: { policyId: detail.id } } }));
      confirmDelete = false;
      toasts.info('Draft deleted');
      await loadDetail(detail.id);
      void loadList();
    } catch {
      toasts.error("The draft wasn't deleted. Try again.");
    } finally {
      busy = null;
    }
  }

  async function publish() {
    if (!detail || !draft) return;
    busy = 'publish';
    try {
      const r = await unwrap(
        api.POST('/api/policies/{policyId}/draft/publish', {
          params: { path: { policyId: detail.id } },
          body: { revision: draft.revision },
        }),
      );
      confirmPublish = false;
      toasts.success(`Version ${r.version.version} published`);
      await loadDetail(detail.id);
      void loadList();
    } catch (e) {
      confirmPublish = false;
      if (isConflict(e, 'stale-revision')) toasts.error('Someone else saved this draft. Reload to see their changes.');
      else if (e instanceof ApiError && e.status === 422) applyValidation(e);
      else toasts.error("The version wasn't published. Try again.");
    } finally {
      busy = null;
    }
  }

  function onkeydown(e: KeyboardEvent) {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's' && editing) {
      e.preventDefault();
      void save();
    }
  }

  onMount(() => {
    void loadList();
  });
</script>

<svelte:window {onkeydown} />

<div class="flex min-h-0 flex-1">
  <!-- Policy list -->
  <nav aria-label="Policies" class="flex w-60 shrink-0 flex-col border-r border-line bg-surface">
    <h1 class="px-4 pt-5 pb-3 text-xl font-semibold">Policies</h1>
    {#if listError}
      <div class="px-3"><ErrorState compact message="The policy list didn't load." onretry={loadList} /></div>
    {:else if !policies}
      <div class="flex flex-col gap-4 px-4 py-2" aria-busy="true">
        {#each [0, 1, 2, 3, 4, 5] as i (i)}<Skeleton width="{60 + ((i * 13) % 35)}%" height={12} />{/each}
      </div>
    {:else if policies.length === 0}
      <p class="px-4 text-sm text-ink-2">No policies yet.</p>
    {:else}
      <ul class="flex flex-col gap-0.5 overflow-y-auto px-2 pb-4">
        {#each policies as p (p.id)}
          <li>
            <a
              href="/policies?id={p.id}"
              onclick={(e) => {
                e.preventDefault();
                select(p.id);
              }}
              aria-current={p.id === selectedId ? 'page' : undefined}
              class="flex flex-col rounded-sm px-2.5 py-2 hover:bg-surface-2 {p.id === selectedId ? 'bg-surface-2' : ''}"
            >
              <span class="font-medium text-ink">{p.name}</span>
              <span class="flex items-center gap-2 text-xs text-ink-2">
                Version {p.published_version}
                {#if p.has_draft}<Badge tone="accent">Draft</Badge>{/if}
              </span>
            </a>
          </li>
        {/each}
      </ul>
    {/if}
  </nav>

  <!-- Editor -->
  <section aria-label="Criteria editor" class="min-w-0 flex-1 overflow-y-auto">
    {#if detailError}
      <div class="p-6"><ErrorState message="The policy didn't load." onretry={() => loadDetail(selectedId)} /></div>
    {:else if !detail || (detailLoading && detail.id !== selectedId)}
      <div class="flex flex-col gap-3 p-6" aria-busy={policies?.length === 0 ? undefined : 'true'}>
        {#if policies?.length === 0}
          <EmptyState message="No policies yet." />
        {:else}
          <Skeleton width="40%" height={16} />
          {#each [0, 1, 2, 3, 4, 5] as i (i)}<Skeleton width="{50 + ((i * 17) % 45)}%" />{/each}
        {/if}
      </div>
    {:else}
      <div class="flex flex-col gap-4 px-6 py-5">
        <header class="flex flex-wrap items-start gap-4">
          <div class="min-w-0 flex-1">
            <h2 class="text-lg font-semibold">{detail.name}</h2>
            <p class="text-xs text-ink-2">{detail.disclaimer}</p>
            <p class="mt-1 text-xs text-ink-2">
              {#if draft}
                Draft version {draft.version}, saved {dateTime(draft.updated_at)} by {draft.updated_by.name}. Published version {detail.published.version}.
              {:else}
                Version {detail.published.version}, published {dateTime(detail.published.published_at)} by {detail.published.updated_by.name}.
              {/if}
            </p>
          </div>
          {#if detail.can_edit}
            <div class="flex flex-wrap items-center gap-2">
              {#if !draft}
                <Button variant="primary" loading={busy === 'create'} onclick={createDraft}>Create draft</Button>
              {:else}
                <Button variant="danger" onclick={() => (confirmDelete = true)}>Delete draft</Button>
                <Button loading={busy === 'save'} onclick={save}>Save draft <Kbd>Ctrl S</Kbd></Button>
                <Button
                  variant="primary"
                  disabled={dirty}
                  aria-describedby={dirty ? 'publish-reason' : undefined}
                  onclick={() => (confirmPublish = true)}>Publish version</Button
                >
              {/if}
            </div>
          {/if}
        </header>
        {#if dirty}<p id="publish-reason" class="-mt-2 text-right text-xs text-ink-2">Unsaved changes. Save the draft before publishing.</p>{/if}
        {#if formError}<p role="alert" class="rounded-sm bg-danger-soft px-3 py-2 text-xs text-danger-ink">{formError}</p>{/if}

        {#if editing && tree}
          <TreeEditor node={tree} path="tree" {ctx} />
        {:else}
          {#if !detail.can_edit}
            <p class="text-xs text-ink-2">Read only. Physicians and admins edit policies.</p>
          {/if}
          <ul role="tree" aria-label="Criteria, version {detail.published.version}" class="u-card px-4 py-2">
            <TreeView node={detail.draft?.tree ?? detail.published.tree} />
          </ul>
        {/if}
      </div>
    {/if}
  </section>

  <!-- Replay -->
  <aside aria-labelledby="replay-h" class="flex w-[360px] shrink-0 flex-col gap-3 overflow-y-auto border-l border-line bg-surface px-5 py-5">
    <h2 id="replay-h" class="text-base font-semibold">Replay</h2>
    {#if !detail || !editing}
      <p class="text-sm text-ink-2">
        {detail && !detail.can_edit ? 'Replay runs on drafts, which physicians and admins edit.' : 'Create a draft to edit and see which cases change.'}
      </p>
    {:else if !valid}
      <p class="text-sm text-ink-2">Fix the highlighted fields to run the replay.</p>
    {:else if replayError}
      <ErrorState compact message={dirty ? 'Replay failed. Your edits are kept.' : 'Replay failed. Your draft is saved.'} onretry={() => detail && tree && runReplay(detail.id, JSON.stringify(tree))} />
    {:else if !replay}
      <div class="flex flex-col gap-3" aria-busy="true">
        <Skeleton width="70%" height={14} />
        <Skeleton width="90%" />
        <Skeleton width="80%" />
      </div>
    {:else}
      <div class="flex flex-col gap-3 transition-opacity {replayBusy ? 'opacity-50' : ''}" aria-busy={replayBusy ? 'true' : undefined}>
        <p role="status" class="text-sm">
          <span class="num text-lg font-semibold">{replay.changed}</span> of <span class="num">{replay.evaluated}</span> cases change
        </p>
        <p class="text-xs text-ink-2">
          Open cases and cases decided in the last {replay.window_days} days{replay.truncated ? `, newest ${replay.evaluated} only` : ''}.
        </p>
        {#if replay.transitions.length === 0}
          <p class="text-sm text-ink-2">No case changes recommendation.</p>
        {:else}
          <ul class="flex flex-col divide-y divide-line border-y border-line">
            {#each replay.transitions as t, i (`${t.from}-${t.to}`)}
              <li class="py-1">
                <button
                  type="button"
                  class="flex w-full items-start gap-2 rounded-sm px-1 py-1.5 text-left hover:bg-surface-2"
                  aria-expanded={openTransition === i}
                  aria-controls="replay-cases-{i}"
                  onclick={() => (openTransition = openTransition === i ? null : i)}
                >
                  <span class="mt-1 transition-transform {openTransition === i ? 'rotate-90' : ''}"><Glyph name="chevron" /></span>
                  <span><span class="num font-semibold">{t.count}</span> from {RECOMMENDATION[t.from].label} to {RECOMMENDATION[t.to].label}</span>
                </button>
                {#if openTransition === i}
                  <ul id="replay-cases-{i}" class="mb-1 ml-6 flex flex-col gap-0.5">
                    {#each t.cases as c (c.id)}
                      <li class="flex items-center justify-between gap-2 text-xs">
                        <a href="/cases/{c.id}" onclick={link} class="num text-accent-ink underline underline-offset-2">{c.member_id}</a>
                        <span class="text-ink-2">{CASE_STATUS[c.status]}</span>
                      </li>
                    {/each}
                    {#if t.count > t.cases.length}<li class="text-xs text-ink-2">and {t.count - t.cases.length} more</li>{/if}
                  </ul>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}
  </aside>
</div>

{#if detail && draft}
  <ConfirmDialog
    open={confirmPublish}
    title="Publish version {draft.version}?"
    message="{detail.open_case_count} open cases will use it from now on. Decided cases keep their version."
    confirmLabel="Publish version"
    busy={busy === 'publish'}
    onconfirm={publish}
    oncancel={() => (confirmPublish = false)}
  />
  <ConfirmDialog
    open={confirmDelete}
    title="Delete draft?"
    message="Version {draft.version} and its unsaved edits are discarded. The published version stays."
    confirmLabel="Delete draft"
    danger
    busy={busy === 'delete'}
    onconfirm={deleteDraft}
    oncancel={() => (confirmDelete = false)}
  />
{/if}
