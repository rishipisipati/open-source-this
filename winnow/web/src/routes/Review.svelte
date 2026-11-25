<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, unwrap, reason, ApiError } from '../lib/api/client';
  import type { Batch, CodeWrite, Doc, NearDups, Privileged, QueueItem, QueuePage, Thread, Why } from '../lib/api/types';
  import { router, link } from '../lib/router.svelte';
  import { toasts } from '../lib/stores/toast.svelte';
  import { isTyping } from '../lib/components/rowNav';
  import { addrLine, BASIS_LONG, bytes, codeWords, docLabel, summaryFromDraft, who, RULE_LABEL } from '../lib/coding';
  import { date, dateTime, decimal, int, percent, relative } from '../lib/format';
  import CodeChips from '../lib/components/CodeChips.svelte';
  import ScoreBar from '../lib/components/ScoreBar.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Button from '../lib/components/Button.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import DocBody from '../lib/review/DocBody.svelte';
  import ThreadTree from '../lib/review/ThreadTree.svelte';
  import DiffModal from '../lib/review/DiffModal.svelte';
  import WhyPanel from '../lib/review/WhyPanel.svelte';

  // Review (signature screen): queue | document | coding + Thread / Near-dups / Why. Keyboard-first.
  // Saving is optimistic: the queue row and cached document change at once; on failure they roll back.

  const batchParam = $derived(router.query.get('batch'));
  const batchId = $derived(batchParam && /^\d+$/.test(batchParam) ? Number(batchParam) : null);
  const hq = $derived(router.query.get('q') ?? '');

  let page = $state<QueuePage | null>(null);
  let items = $state<QueueItem[]>([]);
  let queueError = $state<string | null>(null);
  let cursor: string | null = null;
  let batches = $state<Batch[]>([]);

  let currentId = $state<number | null>(null);
  let doc = $state<Doc | null>(null);
  let docError = $state<string | null>(null);
  let shown = $state<Doc | null>(null); // the family member in the reading pane
  let memberId = $state<number | null>(null);

  // Draft codes for the current document.
  let responsive = $state<boolean | null>(null);
  let privileged = $state<Privileged>(null);
  let hot = $state(false);
  let note = $state('');
  let family = $state(true);
  let basisPending = $state(false);
  let savedNote = $state('');

  let side = $state<'thread' | 'neardups' | 'why'>('thread');
  let thread = $state<Thread | null>(null);
  let near = $state<NearDups | null>(null);
  let why = $state<Why | null>(null);
  let sideError = $state<string | null>(null);
  let diffAgainst = $state<number | null | undefined>(undefined);
  let announce = $state('');

  let noteEl: HTMLTextAreaElement | null = $state(null);
  let treeEl: HTMLElement | null = $state(null);
  let listEl: HTMLElement | null = $state(null);
  let docPane: HTMLElement | null = $state(null);

  const cache = new Map<number, Promise<Doc>>();
  const pending = new Map<number, Promise<unknown>>();

  function fetchDoc(id: number): Promise<Doc> {
    let p = cache.get(id);
    if (!p) {
      p = unwrap(api.GET('/api/documents/{id}', { params: { path: { id }, query: hq ? { q: hq } : {} } }));
      p.catch(() => cache.delete(id));
      cache.set(id, p);
    }
    return p;
  }

  async function loadQueue(more = false) {
    queueError = null;
    try {
      const query = { limit: 100, ...(more && cursor ? { cursor } : {}) };
      const p =
        batchId != null
          ? await unwrap(api.GET('/api/batches/{id}/queue', { params: { path: { id: batchId }, query } }))
          : await unwrap(api.GET('/api/queue/prioritized', { params: { query } }));
      const seen = new Set(items.map((i) => i.doc_id));
      const fresh = more ? p.items.filter((i) => !seen.has(i.doc_id)) : p.items;
      items = more ? [...items, ...fresh] : p.items;
      cursor = fresh.length ? p.next_cursor : null;
      page = p;
      if (!more && currentId == null) {
        const want = router.query.get('doc');
        const first = items.find((i) => i.codes.status === 'uncoded') ?? items[0];
        select(want && /^\d+$/.test(want) ? Number(want) : (first?.doc_id ?? null));
      }
    } catch (e) {
      queueError = reason(e);
    }
  }

  onMount(() => {
    unwrap(api.GET('/api/batches'))
      .then((b) => (batches = b))
      .catch(() => {});
  });

  let lastSource: number | null | undefined = undefined;
  $effect(() => {
    const b = batchId;
    if (b === lastSource) return;
    lastSource = b;
    items = [];
    page = null;
    cursor = null;
    currentId = null;
    doc = null;
    void loadQueue();
  });

  const index = $derived(currentId == null ? -1 : items.findIndex((i) => i.doc_id === currentId));
  const item = $derived(index >= 0 ? items[index] : null);

  function resetDraft(d: Doc) {
    responsive = d.codes.responsive;
    privileged = d.codes.privileged;
    hot = d.codes.hot;
    note = d.codes.note;
    savedNote = d.codes.note;
    basisPending = false;
    family = d.family.members.length > 1;
  }

  function select(id: number | null) {
    if (id == null) {
      currentId = null;
      doc = null;
      return;
    }
    currentId = id;
    docError = null;
    router.setQuery({ doc: String(id) });
    const known = doc?.id === id;
    if (!known) doc = null;
    fetchDoc(id).then(
      (d) => {
        if (currentId !== id) return;
        doc = d;
        shown = d;
        memberId = d.id;
        resetDraft(d);
        const pos = index >= 0 ? `${index + 1 + (items[0]?.position ?? 1) - 1}` : '';
        announce = `Document ${pos ? `${pos} of ${int(page?.total)}` : docLabel(d.id)}, from ${who(d.headers.from)}, ${codeWords(d.codes).toLowerCase()}`;
        loadSide(id);
        prefetch();
      },
      (e) => {
        if (currentId === id) docError = reason(e);
      },
    );
    void tick().then(() => {
      listEl?.querySelector(`[data-doc="${id}"]`)?.scrollIntoView({ block: 'nearest' });
      docPane?.scrollTo(0, 0);
    });
  }

  function prefetch() {
    for (let k = 1; k <= 2; k++) {
      const n = items[index + k];
      if (n) void fetchDoc(n.doc_id).catch(() => {});
    }
    if (index >= items.length - 5 && cursor) void loadQueue(true);
  }

  function loadSide(id: number) {
    thread = null;
    near = null;
    why = null;
    sideError = null;
    const fail = (e: unknown) => {
      if (currentId === id) sideError = reason(e);
    };
    unwrap(api.GET('/api/documents/{id}/thread', { params: { path: { id } } })).then((t) => currentId === id && (thread = t), fail);
    unwrap(api.GET('/api/documents/{id}/near-dups', { params: { path: { id } } })).then((n) => currentId === id && (near = n), fail);
    unwrap(api.GET('/api/documents/{id}/why', { params: { path: { id } } })).then((w) => currentId === id && (why = w), fail);
  }

  function move(dir: 1 | -1) {
    if (!items.length) return;
    const i = index < 0 ? (dir === 1 ? 0 : items.length - 1) : index + dir;
    const n = items[i];
    if (n) select(n.doc_id);
    else if (dir === 1 && cursor) void loadQueue(true);
  }

  function showMember(id: number) {
    memberId = id;
    if (doc && id === doc.id) {
      shown = doc;
      return;
    }
    shown = null;
    fetchDoc(id).then(
      (d) => memberId === id && (shown = d),
      (e) => (docError = reason(e)),
    );
  }

  const dirty = $derived(
    !!doc &&
      (responsive !== doc.codes.responsive || privileged !== doc.codes.privileged || hot !== doc.codes.hot || note !== savedNote),
  );

  function setRow(id: number, codes: QueueItem['codes']) {
    items = items.map((r) => (r.doc_id === id ? { ...r, codes } : r));
  }

  async function persist(prev: Doc, write: Omit<CodeWrite, 'version'>) {
    const id = prev.id;
    const row = items.find((r) => r.doc_id === id)?.codes;
    const opt = summaryFromDraft(write, prev.codes.tags);
    const wasUncoded = prev.codes.status === 'uncoded';
    setRow(id, opt);
    cache.set(id, Promise.resolve({ ...prev, codes: { ...prev.codes, ...opt, note: write.note } }));
    if (page && wasUncoded && opt.status !== 'uncoded') page = { ...page, coded: page.coded + 1 };
    const before = pending.get(id);
    const run = (async () => {
      await before?.catch(() => {});
      const latest = await (cache.get(id) ?? Promise.resolve(prev));
      return unwrap(
        api.PUT('/api/documents/{id}/codes', { params: { path: { id } }, body: { ...write, version: latest.codes.version } }),
      );
    })();
    pending.set(id, run);
    try {
      const r = await run;
      const base = await (cache.get(id) ?? Promise.resolve(prev));
      cache.set(id, Promise.resolve({ ...base, codes: r.codes }));
      setRow(id, r.codes);
      for (const f of r.family_applied) if (f !== id && items.some((x) => x.doc_id === f)) setRow(f, opt);
      if (doc?.id === id) {
        doc = { ...doc, codes: r.codes };
        savedNote = r.codes.note;
      }
      const fam = r.family_applied.length > 1 ? ` · family of ${r.family_applied.length}` : '';
      toasts.success(`Coded ${docLabel(id)} ${codeWords(r.codes)}${fam}`);
    } catch (e) {
      cache.set(id, Promise.resolve(prev));
      if (row) setRow(id, row);
      if (page && wasUncoded && opt.status !== 'uncoded') page = { ...page, coded: page.coded - 1 };
      if (doc?.id === id) {
        doc = prev;
        resetDraft(prev);
      }
      if (e instanceof ApiError && e.status === 409) {
        cache.delete(id);
        toasts.error(`Someone else coded ${docLabel(id)} first. Your change was undone; open it again to see their codes.`, {
          label: 'Open',
          run: () => select(id),
        });
      } else {
        toasts.error(`Couldn't save the code for ${docLabel(id)}. Your change was undone. ${reason(e)}`, {
          label: 'Retry',
          run: () => void persist(prev, write),
        });
      }
    } finally {
      if (pending.get(id) === run) pending.delete(id);
    }
  }

  function saveAndNext() {
    if (!doc) return;
    if (dirty) {
      void persist(doc, {
        responsive,
        privileged,
        hot,
        note: note.slice(0, 500),
        tags: doc.codes.tags,
        apply_to_family: family && doc.family.members.length > 1,
        batch_id: batchId,
      });
    }
    move(1);
  }

  function togglePrivileged() {
    if (privileged) {
      privileged = null;
      basisPending = false;
    } else basisPending = true;
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey) return;
    if (document.querySelector('[aria-modal="true"]')) return;
    if (isTyping(e)) {
      if (e.key === 'Escape' && e.target === noteEl) {
        e.preventDefault();
        noteEl?.blur();
      }
      return;
    }
    const t = e.target as HTMLElement;
    if (basisPending) {
      if (e.key === 'a' || e.key === 'w' || e.key === 'Escape') {
        e.preventDefault();
        if (e.key !== 'Escape') privileged = e.key === 'a' ? 'attorney_client' : 'work_product';
        basisPending = false;
        return;
      }
      basisPending = false;
    }
    const k = e.key;
    let handled = true;
    if (k === 'j') move(1);
    else if (k === 'k') move(-1);
    else if (k === 'r') responsive = true;
    else if (k === 'n') responsive = false;
    else if (k === 'p') togglePrivileged();
    else if (k === 'h') hot = !hot;
    else if (k === 'f') family = !family;
    else if (k === '/') noteEl?.focus();
    else if (k === 't') {
      side = 'thread';
      void tick().then(() => treeEl?.querySelector<HTMLElement>('[tabindex="0"]')?.focus());
    } else if (k === 'd') openDiff(null);
    else if (k === 'w') side = 'why';
    else if (k === '[' || k === ']') {
      const ms = doc?.family.members ?? [];
      const i = ms.findIndex((m) => m.doc_id === memberId);
      const n = ms[(i + (k === ']' ? 1 : -1) + ms.length) % ms.length];
      if (n) showMember(n.doc_id);
    } else if (k === 'Enter') {
      if (t.closest('button, a, input, select, textarea, [role=treeitem], [role=tab], [role=radio]')) handled = false;
      else saveAndNext();
    } else handled = false;
    if (handled) e.preventDefault();
  }

  function openDiff(against: number | null) {
    if (!doc) return;
    if (!doc.near_dup_group_id && against == null) {
      toasts.info(`${docLabel(doc.id)} has no near-duplicates at 0.80 or above.`);
      return;
    }
    diffAgainst = against;
  }

  const sourceValue = $derived(batchId != null ? 'batch' : 'prioritized');
  const batchName = $derived(page?.source.kind === 'batch' ? page.source.name : (batches.find((b) => b.id === batchId)?.name ?? 'Batch'));
  const fallbackBatch = $derived(batches.find((b) => b.kind !== 'validation') ?? batches[0]);
  function pickSource(v: 'batch' | 'prioritized') {
    if (v === 'prioritized') router.go('/review');
    else if (batchId == null && fallbackBatch) router.go(`/review?batch=${fallbackBatch.id}`);
  }
  const allCoded = $derived(!!page && items.length > 0 && page.coded >= page.total && items.every((i) => i.codes.status !== 'uncoded'));
  const posLabel = $derived(item ? `${int(item.position)} / ${int(page?.total)}` : '');
  const suggest = $derived(why?.privilege_hits ?? []);
</script>

<svelte:window {onkeydown} />

<h1 class="sr-only">Review</h1>
<p class="sr-only" aria-live="polite">{announce}</p>

<div class="grid min-h-0 flex-1 grid-cols-[300px_minmax(560px,1fr)_360px] overflow-hidden">
  <!-- Queue -->
  <nav aria-label="Queue" class="flex min-h-0 flex-col border-r border-line bg-surface">
    <div class="flex flex-col gap-2 border-b border-line p-3">
      <Segmented
        label="Queue source"
        size="sm"
        value={sourceValue}
        onchange={pickSource}
        options={[
          { value: 'batch', label: batchId != null || fallbackBatch ? 'Batch' : 'No batches' },
          { value: 'prioritized', label: 'Prioritized' },
        ]}
      />
      {#if batchId != null || fallbackBatch}
        {@const bname = batchId != null ? batchName : fallbackBatch?.name}
        <p class="truncate text-xs text-ink-2" title={bname}>Batch: {bname}</p>
      {/if}
      {#if page}
        <div class="flex items-baseline justify-between text-xs text-ink-2">
          <span><span class="num font-mono">{int(page.coded)}</span> of <span class="num font-mono">{int(page.total)}</span> coded</span>
          <span class="num font-mono">{percent(page.total ? page.coded / page.total : 0, 1)}</span>
        </div>
        <div class="h-1 overflow-hidden rounded-full bg-surface-3" aria-hidden="true"><div class="h-full bg-chart-1" style="width: {page.total ? (page.coded / page.total) * 100 : 0}%"></div></div>
      {/if}
    </div>
    {#if queueError}
      <div class="p-3"><ErrorState message={queueError} onretry={() => loadQueue()} /></div>
    {:else if !page}
      <div class="flex flex-col gap-4 p-3" aria-busy="true">{#each { length: 8 } as _, i (i)}<div class="flex flex-col gap-1.5"><Skeleton width="85%" /><Skeleton width="55%" /></div>{/each}</div>
    {:else if items.length === 0 || allCoded}
      <EmptyState compact message={batchId != null ? 'This batch is fully coded.' : 'Nothing left in the prioritized queue.'}>
        {#snippet action()}
          <div class="flex flex-col items-center gap-2">
            <a class="text-sm text-accent underline" href="/search" onclick={link}>Back to Search</a>
            {#if batchId != null}<a class="text-sm text-accent underline" href="/review" onclick={link}>Open prioritized queue</a>{/if}
          </div>
        {/snippet}
      </EmptyState>
    {/if}
    {#if items.length && !allCoded}
      <ul
        bind:this={listEl}
        role="listbox"
        aria-label="Documents in queue"
        tabindex="0"
        aria-activedescendant={currentId != null && index >= 0 ? `q-${currentId}` : undefined}
        class="w-focus min-h-0 flex-1 overflow-auto"
      >
        {#each items as it (it.doc_id)}
          {@const here = it.doc_id === currentId}
          <li
            id="q-{it.doc_id}"
            data-doc={it.doc_id}
            role="option"
            aria-selected={here}
            class="grid h-[52px] cursor-pointer grid-cols-[32px_1fr] gap-x-1 border-b border-line px-3 py-1.5 {here ? 'w-row-current' : 'hover:bg-surface-2'}"
            onclick={() => select(it.doc_id)}
            onkeydown={() => {}}
          >
            <span class="num row-span-2 font-mono text-2xs text-ink-3">{it.position}</span>
            <span class="truncate text-sm font-semibold">{it.subject || '(no subject)'}</span>
            <span class="flex min-w-0 items-center gap-2 text-xs text-ink-2">
              <span class="min-w-0 flex-1 truncate">{it.kind === 'attachment' && !it.from ? 'Attachment' : who(it.from)} · {date(it.date)}</span>
              {#if page?.source.kind === 'prioritized'}<ScoreBar value={it.score} />{/if}
              <CodeChips codes={it.codes} />
            </span>
          </li>
        {/each}
      </ul>
    {/if}
  </nav>

  <!-- Document -->
  <section aria-label="Document" tabindex="-1" bind:this={docPane} class="w-focus min-h-0 overflow-auto bg-surface">
    {#if docError}
      <div class="p-6"><ErrorState message={docError} onretry={() => select(currentId)} /></div>
    {:else if currentId == null}
      {#if page && items.length === 0}<EmptyState message="No document selected." />{/if}
    {:else if !doc}
      <div class="mx-auto flex max-w-[72ch] flex-col gap-3 px-6 py-8" aria-busy="true">
        <Skeleton width="60%" height={18} />
        <div class="flex flex-col gap-2 rounded-md bg-surface-2 p-4">{#each { length: 5 } as _, i (i)}<Skeleton width="70%" />{/each}</div>
        {#each { length: 12 } as _, i (i)}<Skeleton width={i % 4 === 3 ? '50%' : '96%'} />{/each}
      </div>
    {:else}
      <div class="sticky top-0 z-10 flex items-center gap-3 border-b border-line bg-surface px-5 py-2 text-xs text-ink-2">
        <span class="num font-mono text-ink">{docLabel(doc.id)}</span>
        {#if posLabel}<span class="num font-mono">{posLabel}</span>{/if}
        <span class="flex-1"></span>
        <span>Family of {doc.family.members.length} · {doc.thread_id ? `Thread ${thread?.message_count ?? ''}`.trim() : 'No thread'} · Held by {doc.also_held_by.length + 1} custodian{doc.also_held_by.length ? 's' : ''}</span>
        <Button size="sm" variant="ghost" aria-label="Previous document" onclick={() => move(-1)}>‹</Button>
        <Button size="sm" variant="ghost" aria-label="Next document" onclick={() => move(1)}>›</Button>
        <a class="u-btn u-btn-secondary h-7 px-2.5" href="/search?q={encodeURIComponent(hq)}" onclick={link}>Open in Search</a>
      </div>
      <article class="mx-auto max-w-[calc(72ch+48px)] px-6 pb-16 pt-5">
        <h2 class="mb-3 text-xl font-semibold">{doc.headers.subject || doc.filename || '(no subject)'}</h2>
        <dl class="mb-4 grid grid-cols-[84px_1fr] gap-x-3 gap-y-0.5 rounded-md border border-line bg-surface-2 px-4 py-3 font-mono text-xs">
          {#if doc.headers.from}<dt class="text-ink-3">From</dt><dd class="truncate">{addrLine(doc.headers.from)}</dd>{/if}
          {#if doc.headers.to.length}<dt class="text-ink-3">To</dt><dd class="truncate">{doc.headers.to.map(addrLine).join(', ')}</dd>{/if}
          {#if doc.headers.cc.length}<dt class="text-ink-3">Cc</dt><dd class="truncate">{doc.headers.cc.map(addrLine).join(', ')}</dd>{/if}
          <dt class="text-ink-3">Date</dt><dd>{dateTime(doc.headers.date)} UTC</dd>
          <dt class="text-ink-3">Custodian</dt><dd class="truncate">{doc.custodian.name}{doc.also_held_by.length ? `, also ${doc.also_held_by.map((h) => h.name).join(', ')}` : ''}</dd>
          <dt class="text-ink-3">Hash</dt><dd class="truncate">sha256 {doc.sha256.slice(0, 5)}…{doc.sha256.slice(-4)}{doc.headers.message_id ? ` · Message-ID ${doc.headers.message_id}` : ''}</dd>
        </dl>
        {#if doc.family.members.length > 1}
          <div role="tablist" aria-label="Family" class="mb-4 flex gap-1 overflow-x-auto border-b border-line">
            {#each doc.family.members as m (m.doc_id)}
              <button
                type="button"
                role="tab"
                aria-selected={memberId === m.doc_id}
                tabindex={memberId === m.doc_id ? 0 : -1}
                class="u-tab whitespace-nowrap text-sm"
                onclick={() => showMember(m.doc_id)}
              >{m.kind === 'message' ? 'Message' : m.filename}{#if m.kind === 'attachment'}<span class="ml-1 font-mono text-2xs text-ink-3">{m.extraction_note ? 'text' : bytes(m.size_bytes)}</span>{/if}</button>
            {/each}
          </div>
        {/if}
        {#if !shown}
          <div aria-busy="true" class="flex flex-col gap-2">{#each { length: 8 } as _, i (i)}<Skeleton width="92%" />{/each}</div>
        {:else}
          {#if shown.extraction_note}<p class="mb-3 rounded-sm bg-surface-2 px-3 py-2 text-xs text-ink-2">{shown.extraction_note}</p>{/if}
          <DocBody text={shown.body_text} highlights={shown.highlights} />
        {/if}
      </article>
    {/if}
  </section>

  <!-- Coding -->
  <aside aria-label="Coding" class="flex min-h-0 flex-col border-l border-line bg-surface">
    <div class="flex flex-col gap-2 border-b border-line p-3">
      <p id="resp-h" class="text-xs font-semibold text-ink-2">Responsiveness</p>
      <div role="radiogroup" aria-labelledby="resp-h" class="grid grid-cols-2 gap-2">
        <button type="button" role="radio" aria-checked={responsive === true} aria-keyshortcuts="r" class="w-code-btn w-r" disabled={!doc} onclick={() => (responsive = responsive === true ? null : true)}>
          <i class="w-glyph w-glyph-r" aria-hidden="true"></i><span class="flex-1 text-left">Responsive</span><Kbd>r</Kbd>
        </button>
        <button type="button" role="radio" aria-checked={responsive === false} aria-keyshortcuts="n" class="w-code-btn w-nr" disabled={!doc} onclick={() => (responsive = responsive === false ? null : false)}>
          <i class="w-glyph w-glyph-nr" aria-hidden="true"></i><span class="flex-1 text-left">Not responsive</span><Kbd>n</Kbd>
        </button>
      </div>
      <div class="grid grid-cols-2 gap-2">
        <button type="button" aria-pressed={!!privileged} aria-keyshortcuts="p" class="w-code-btn w-p" disabled={!doc} onclick={togglePrivileged}>
          <i class="w-glyph w-glyph-p" aria-hidden="true"></i><span class="flex-1 text-left">Privileged{privileged ? ` · ${privileged === 'attorney_client' ? 'AC' : 'WP'}` : ''}</span><Kbd>p</Kbd>
        </button>
        <button type="button" aria-pressed={hot} aria-keyshortcuts="h" class="w-code-btn w-h" disabled={!doc} onclick={() => (hot = !hot)}>
          <i class="w-glyph w-glyph-h" aria-hidden="true"></i><span class="flex-1 text-left">Hot</span><Kbd>h</Kbd>
        </button>
      </div>
      {#if basisPending || privileged}
        <div role="radiogroup" aria-label="Privilege basis" class="flex items-center gap-2 text-xs">
          <span class="text-ink-2">{basisPending ? 'Basis: press a or w (Esc cancels)' : 'Basis'}</span>
          {#each ['attorney_client', 'work_product'] as const as b (b)}
            <button type="button" role="radio" aria-checked={privileged === b} class="u-btn u-btn-secondary h-7 px-2 {privileged === b ? 'w-row-current' : ''}" onclick={() => { privileged = b; basisPending = false; }}>
              {BASIS_LONG[b]} <Kbd>{b === 'attorney_client' ? 'a' : 'w'}</Kbd>
            </button>
          {/each}
        </div>
      {/if}
      {#if suggest.length && !privileged}
        <p class="rounded-sm border border-dotted border-line-strong px-2 py-1.5 text-xs text-ink-2">
          <span aria-hidden="true" class="mr-1 font-semibold">?</span>Possibly privileged: {[...new Set(suggest.map((h) => RULE_LABEL[h.rule]?.toLowerCase()))].join(' and ')} matched.
          <button type="button" class="text-accent underline" onclick={() => (side = 'why')}>See Why</button>
        </p>
      {/if}
      <label class="sr-only" for="code-note">Note</label>
      <textarea id="code-note" bind:this={noteEl} bind:value={note} maxlength="500" rows="2" placeholder="Note (press / to write)" class="u-input h-auto resize-none py-1.5" disabled={!doc} aria-keyshortcuts="/" aria-describedby="note-count"></textarea>
      <div class="flex items-center justify-between text-xs text-ink-2">
        <label class="flex items-center gap-1.5">
          <input type="checkbox" bind:checked={family} disabled={!doc || (doc?.family.members.length ?? 0) < 2} aria-keyshortcuts="f" />
          Apply to family ({doc?.family.members.length ?? 0} docs) <Kbd>f</Kbd>
        </label>
        <span id="note-count" class="num font-mono">{note.length}/500</span>
      </div>
      <Button variant="primary" class="h-9 w-full" disabled={!doc} onclick={saveAndNext} aria-keyshortcuts="Enter">Save & next <span class="font-mono text-2xs opacity-80">Enter</span></Button>
      <p class="text-xs text-ink-3" aria-live="polite">
        {#if dirty}Unsaved{:else if doc?.codes.coded_at}Coded {relative(doc.codes.coded_at)} by {doc.codes.coded_by_demo ? 'demo-reviewer' : (doc.codes.coded_by?.name ?? 'unknown')}{:else if doc}Uncoded. Winnow suggests; you decide.{/if}
      </p>
    </div>

    <div role="tablist" aria-label="Explanations" class="flex gap-1 border-b border-line px-3">
      {#each [['thread', `Thread${thread ? ` ${thread.message_count}` : ''}`, 't'], ['neardups', `Near-dups${near ? ` ${Math.max(0, near.members.length - 1)}` : ''}`, 'd'], ['why', 'Why', 'w']] as const as [v, l, key] (v)}
        <button type="button" role="tab" id="side-tab-{v}" aria-controls="side-panel" aria-selected={side === v} tabindex={side === v ? 0 : -1} aria-keyshortcuts={key} class="u-tab text-sm" onclick={() => (side = v)}>{l}</button>
      {/each}
    </div>
    <div id="side-panel" tabindex="0" role="tabpanel" aria-labelledby="side-tab-{side}" class="min-h-0 flex-1 overflow-auto p-3">
      {#if sideError}
        <ErrorState compact message={sideError} onretry={() => currentId != null && loadSide(currentId)} />
      {:else if !doc}
        <p class="text-sm text-ink-3">Select a document.</p>
      {:else if side === 'thread'}
        {#if !thread}<div aria-busy="true" class="flex flex-col gap-2">{#each { length: 4 } as _, i (i)}<Skeleton width="90%" />{/each}</div>
        {:else if thread.nodes.length <= 1}<p class="text-sm text-ink-2">This message is not part of a thread.</p>
        {:else}<ThreadTree {thread} current={doc.id} bind:el={treeEl} onjump={(id) => select(id)} />{/if}
      {:else if side === 'neardups'}
        {#if !near}<div aria-busy="true" class="flex flex-col gap-2">{#each { length: 3 } as _, i (i)}<Skeleton width="90%" />{/each}</div>
        {:else if near.members.length <= 1}<p class="text-sm text-ink-2">No near-duplicates at {decimal(near.threshold || 0.8, 2)} or above.</p>
        {:else}
          <ul class="flex flex-col">
            {#each near.members as m (m.doc_id)}
              <li class="flex items-center gap-2 border-b border-line py-1.5 text-sm {m.doc_id === doc.id ? 'w-row-current px-1' : ''}">
                <span class="num w-10 font-mono text-xs">{decimal(m.jaccard, 2)}</span>
                <span class="min-w-0 flex-1 truncate" title={m.subject}>{m.subject}{m.is_pivot ? ' (pivot)' : ''}</span>
                <CodeChips codes={m.codes} />
                {#if m.doc_id !== doc.id}<Button size="sm" variant="ghost" onclick={() => openDiff(m.doc_id)} aria-label="Diff with {docLabel(m.doc_id)}">Diff</Button>{/if}
              </li>
            {/each}
          </ul>
          <Button size="sm" class="mt-2" onclick={() => openDiff(null)} aria-keyshortcuts="d">Diff with pivot <Kbd>d</Kbd></Button>
        {/if}
      {:else if !why}<div aria-busy="true" class="flex flex-col gap-2">{#each { length: 5 } as _, i (i)}<Skeleton width="90%" />{/each}</div>
      {:else}<WhyPanel {why} />{/if}
    </div>
    <p class="border-t border-line bg-surface-2 px-3 py-1.5 text-2xs leading-5 text-ink-2">
      <Kbd>j</Kbd>/<Kbd>k</Kbd> move · <Kbd>r</Kbd> <Kbd>n</Kbd> <Kbd>p</Kbd> <Kbd>h</Kbd> code · <Kbd>f</Kbd> family · <Kbd>/</Kbd> note · <Kbd>Enter</Kbd> save & next · <Kbd>?</Kbd> all keys
    </p>
  </aside>
</div>

{#if diffAgainst !== undefined && doc}
  <DiffModal docId={doc.id} against={diffAgainst} onclose={() => (diffAgainst = undefined)} />
{/if}
