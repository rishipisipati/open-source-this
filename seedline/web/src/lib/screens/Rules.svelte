<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { api, call, isAbort, ApiError, type Flip, type ReplayResult, type Rule, type RuleSet, type Schemas } from '../api/client';
  import Button from '../components/Button.svelte';
  import Kbd from '../components/Kbd.svelte';
  import Pill from '../components/Pill.svelte';
  import Modal from '../components/Modal.svelte';
  import Input from '../components/Input.svelte';
  import Skeleton from '../components/Skeleton.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import ErrorState from '../components/ErrorState.svelte';
  import VerdictPill from '../components/VerdictPill.svelte';
  import Icon from '../components/Icon.svelte';
  import RuleCard from './rules/RuleCard.svelte';
  import ReplayPane, { type FlipFilter } from './rules/ReplayPane.svelte';
  import { useKeys } from '../stores/keys.svelte';
  import { toast } from '../stores/toast.svelte';
  import { announce, openCreator } from '../stores/ui.svelte';
  import { clone, countChanges } from '../rules/diff';
  import { newRuleId } from '../rules/fields';
  import { bps, count, money, dateTime } from '../format';

  type VersionSummary = Schemas['RuleVersionSummary'];

  let live = $state<RuleSet | null>(null);
  let draft = $state<RuleSet | null>(null);
  let rules = $state<Rule[]>([]);
  let savedJson = $state('[]');
  let loading = $state(true);
  let loadError = $state<unknown>(null);

  let expanded = $state(0);
  let lifted = $state<number | null>(null);
  let invalidKeys = $state<string[]>([]);
  let undoStack: string[] = [];
  const nameEls: (HTMLInputElement | null)[] = $state([]);
  let dragRule = -1;

  let replay = $state<ReplayResult | null>(null);
  let flips = $state<Flip[]>([]);
  let pending = $state(false);
  let replayError = $state<string | null>(null);
  let latency = $state<number | null>(null);
  let flipFilter = $state<FlipFilter>('all');
  let flipFocus = $state(0);
  let flipExpanded = $state<number[]>([]);
  let loadingMore = $state(false);
  let controller: AbortController | null = null;
  let retryTick = $state(0);
  let pane: ReplayPane | null = $state(null);

  let saving = $state(false);
  let discarding = $state(false);
  let publishOpen = $state(false);
  let publishing = $state(false);
  let note = $state('');
  let noteError = $state<string | null>(null);
  let historyOpen = $state(false);
  let versions = $state<VersionSummary[] | null>(null);
  let versionsError = $state<unknown>(null);
  let restoring = $state<number | null>(null);

  const liveRules = $derived(live?.rules ?? []);
  const liveById = $derived(new Map(liveRules.map((r) => [r.id, r])));
  const rulesJson = $derived(JSON.stringify(rules));
  const dirty = $derived(rulesJson !== savedJson);
  const changes = $derived(countChanges(rules, liveRules));
  const invalid = $derived(invalidKeys.length > 0 || rules.some((r) => !r.name.trim()));
  const liveVersion = $derived(live?.version ?? null);
  const draftVersion = $derived(draft?.version ?? (live?.version ?? 0) + 1);
  const canPublish = $derived(changes > 0 && !replayError && !invalid);

  const matches = $derived.by(() => {
    const byId = new Map((replay?.rule_matches ?? []).map((m) => [m.rule_id, m.matched]));
    let reached = replay?.request_count ?? 0;
    return rules.map((r) => {
      const m = byId.get(r.id);
      if (!replay || m === undefined) return { matched: null, reached: null };
      const out = { matched: m, reached };
      reached -= m;
      return out;
    });
  });

  async function load() {
    loading = true;
    loadError = null;
    try {
      const r = await call(api.GET('/api/v1/rules'));
      live = r.live;
      draft = r.draft;
      rules = clone(r.draft?.rules ?? r.live?.rules ?? []);
      savedJson = JSON.stringify(rules);
      undoStack = [];
      expanded = Math.min(expanded, Math.max(0, rules.length - 1));
    } catch (e) {
      loadError = e;
    } finally {
      loading = false;
    }
  }
  load();

  // Live replay of the UNSAVED rules, debounced 150 ms. All evaluation happens server-side.
  $effect(() => {
    const body = rulesJson;
    const filter = flipFilter;
    void retryTick;
    if (loading || loadError) return;
    if (invalid) {
      untrack(() => (pending = false));
      return;
    }
    untrack(() => (pending = true));
    const t = setTimeout(() => untrack(() => void runReplay(body, filter, 0)), 150);
    return () => clearTimeout(t);
  });

  async function runReplay(body: string, filter: FlipFilter, offset: number) {
    if (offset === 0) {
      controller?.abort();
      controller = new AbortController();
    }
    const signal = offset === 0 ? controller?.signal : undefined;
    const t0 = performance.now();
    try {
      const r = await call(
        api.POST('/api/v1/rules/replay', {
          body: { rules: JSON.parse(body) as Rule[], flip_filter: filter, flip_offset: offset, flip_limit: 50 },
          signal,
        }),
      );
      if (offset === 0) {
        replay = r;
        flips = r.flips.items;
        flipFocus = Math.min(flipFocus, Math.max(0, flips.length - 1));
        latency = Math.round(performance.now() - t0);
      } else {
        const seen = new Set(flips.map((f) => f.request_id));
        flips = [...flips, ...r.flips.items.filter((f) => !seen.has(f.request_id))];
      }
      replayError = null;
      pending = false;
    } catch (e) {
      if (isAbort(e)) return;
      replayError =
        e instanceof ApiError && e.status === 422
          ? (e.problem?.errors?.map((x) => `${x.pointer}: ${x.message}`).join('; ') ?? e.message)
          : 'failed';
      pending = false;
    }
  }

  async function moreFlips() {
    loadingMore = true;
    await runReplay(rulesJson, flipFilter, flips.length);
    loadingMore = false;
  }

  // ---- editing ----
  function checkpoint() {
    if (undoStack.at(-1) !== rulesJson) undoStack.push(rulesJson);
    if (undoStack.length > 50) undoStack.shift();
  }
  function undo() {
    const prev = undoStack.pop();
    if (prev === undefined) return;
    rules = JSON.parse(prev) as Rule[];
    announce('Edit undone');
  }
  function setInvalid(key: string, v: boolean) {
    invalidKeys = v ? [...new Set([...invalidKeys, key])] : invalidKeys.filter((k) => k !== key);
  }

  async function addRule() {
    if (rules.length >= 20) {
      toast('A rule set holds at most 20 rules.', 'warn');
      return;
    }
    checkpoint();
    rules.push({ id: newRuleId(), name: 'New rule', action: 'auto_approve', conditions: [{ field: 'followers', op: 'gte', value: 10000 }] });
    expanded = rules.length - 1;
    await tick();
    nameEls[expanded]?.focus();
    nameEls[expanded]?.select();
  }
  function removeRule(i: number) {
    checkpoint();
    const [r] = rules.splice(i, 1);
    invalidKeys = invalidKeys.filter((k) => !k.startsWith(`${r?.id}:`));
    expanded = Math.max(0, Math.min(expanded, rules.length - 1));
    announce(`Deleted rule ${r?.name ?? ''}`);
  }
  async function moveRule(from: number, to: number) {
    if (to < 0 || to >= rules.length || from === to) return;
    checkpoint();
    const [r] = rules.splice(from, 1);
    rules.splice(to, 0, r!);
    if (expanded === from) expanded = to;
    if (lifted === from) lifted = to;
    announce(`Moved rule ${from + 1} to position ${to + 1}`);
    await tick();
    document.querySelector<HTMLElement>(`[data-rule-id="${r!.id}"] [aria-label^="Reorder rule"]`)?.focus();
  }
  async function addCondition(ri: number) {
    const rule = rules[ri];
    if (!rule) return;
    if (rule.conditions.length >= 8) {
      toast('A rule holds at most 8 conditions.', 'warn');
      return;
    }
    checkpoint();
    expanded = ri;
    rule.conditions.push({ field: 'posting_rate_bps', op: 'gte', value: 4500 });
    await tick();
    document.querySelector<HTMLElement>(`[data-rule-id="${rule.id}"] [data-cond-index="${rule.conditions.length - 1}"] select`)?.focus();
  }
  function removeCondition(ri: number, ci: number) {
    checkpoint();
    rules[ri]?.conditions.splice(ci, 1);
  }
  async function moveCondition(ri: number, from: number, to: number) {
    const rule = rules[ri];
    if (!rule || to < 0 || to >= rule.conditions.length || from === to) return;
    checkpoint();
    const [c] = rule.conditions.splice(from, 1);
    rule.conditions.splice(to, 0, c!);
    announce(`Moved condition ${from + 1} to position ${to + 1}`);
    await tick();
    document.querySelector<HTMLElement>(`[data-rule-id="${rule.id}"] [data-cond-index="${to}"] select`)?.focus();
  }
  function altMove(delta: number) {
    const active = document.activeElement;
    const condEl = active instanceof HTMLElement ? active.closest<HTMLElement>('[data-cond-index]') : null;
    const ruleEl = active instanceof HTMLElement ? active.closest<HTMLElement>('[data-rule-id]') : null;
    const ri = ruleEl ? rules.findIndex((r) => r.id === ruleEl.dataset.ruleId) : expanded;
    if (condEl && ri >= 0) {
      const ci = Number(condEl.dataset.condIndex);
      void moveCondition(ri, ci, ci + delta);
    } else if (ri >= 0) {
      void moveRule(ri, ri + delta);
    }
  }

  // ---- persistence ----
  async function saveDraft(silent = false): Promise<RuleSet | null> {
    saving = true;
    const snapshot = $state.snapshot(rules) as Rule[];
    try {
      const rs = await call(api.PUT('/api/v1/rules/draft', { body: { revision: draft?.revision, rules: snapshot } }));
      draft = rs;
      savedJson = JSON.stringify(snapshot);
      if (!silent) toast(`Saved draft v${rs.version}.`);
      return rs;
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        toast('This draft changed somewhere else. Reload rules to continue.', 'error', { label: 'Reload', run: () => void load() });
      } else {
        toast(`Couldn't save the draft. ${e instanceof Error ? e.message : ''}`, 'error');
      }
      return null;
    } finally {
      saving = false;
    }
  }

  async function discard() {
    if (discarding) return;
    discarding = true;
    try {
      if (draft) await call(api.DELETE('/api/v1/rules/draft'));
      checkpoint();
      draft = null;
      rules = clone(liveRules);
      savedJson = JSON.stringify(rules);
      toast(liveVersion ? `Draft discarded. Showing live v${liveVersion}.` : 'Draft discarded.', 'info');
    } catch (e) {
      toast(`Couldn't discard the draft. ${e instanceof Error ? e.message : ''}`, 'error');
    } finally {
      discarding = false;
    }
  }

  function openPublish() {
    if (!canPublish) return;
    note = '';
    noteError = null;
    publishOpen = true;
  }
  async function publish(e?: SubmitEvent) {
    e?.preventDefault();
    if (!note.trim()) {
      noteError = 'Add a one-line change note.';
      return;
    }
    publishing = true;
    try {
      let rs = draft;
      if (!rs || dirty) rs = await saveDraft(true);
      if (!rs) return;
      const pub = await call(api.POST('/api/v1/rules/publish', { body: { revision: rs.revision, note: note.trim() } }));
      publishOpen = false;
      toast(`Published v${pub.version}. Live now.`);
      versions = null;
      await load();
    } catch (err) {
      noteError = err instanceof ApiError && err.status === 409 ? 'The draft changed since you opened this. Close and review.' : `Couldn't publish. ${err instanceof Error ? err.message : ''}`;
    } finally {
      publishing = false;
    }
  }

  async function openHistory() {
    historyOpen = true;
    versionsError = null;
    try {
      versions = (await call(api.GET('/api/v1/rules/versions'))).items;
    } catch (e) {
      versionsError = e;
    }
  }
  async function restore(v: number) {
    restoring = v;
    try {
      const rs = await call(api.GET('/api/v1/rules/versions/{version}', { params: { path: { version: v } } }));
      checkpoint();
      rules = clone(rs.rules);
      const saved = await saveDraft(true);
      if (saved) {
        historyOpen = false;
        toast(`Restored v${v} as a draft.`);
      }
    } catch (e) {
      toast(`Couldn't restore v${v}. ${e instanceof Error ? e.message : ''}`, 'error');
    } finally {
      restoring = null;
    }
  }

  // ---- flips ----
  function moveFlip(d: number) {
    if (!flips.length) return;
    flipFocus = Math.max(0, Math.min(flips.length - 1, flipFocus + d));
    pane?.focusFlip(flipFocus);
  }
  function toggleFlip() {
    const f = flips[flipFocus];
    if (!f) return;
    flipExpanded = flipExpanded.includes(f.request_id) ? flipExpanded.filter((x) => x !== f.request_id) : [...flipExpanded, f.request_id];
  }

  useKeys(() => ({
    n: () => void addRule(),
    c: () => void addCondition(expanded),
    'alt+arrowup': () => altMove(-1),
    'alt+arrowdown': () => altMove(1),
    f2: () => {
      nameEls[expanded]?.focus();
      nameEls[expanded]?.select();
    },
    h: () => void openHistory(),
    'mod+enter': () => openPublish(),
    'mod+s': () => {
      if (dirty && !invalid) void saveDraft();
    },
    'mod+z': () => undo(),
    j: () => moveFlip(1),
    k: () => moveFlip(-1),
    e: () => toggleFlip(),
  }));

  const replaySummary = $derived.by(() => {
    if (!replay) return '';
    const d = replay.after.approved - replay.before.approved;
    return `Replay updated: ${d === 0 ? 'no change in approvals' : `${count(Math.abs(d))} ${d > 0 ? 'more' : 'fewer'} approvals`}, ${count(replay.flips.total)} verdicts flip.`;
  });
</script>

<div class="flex h-full min-h-0 flex-col">
  <header class="flex h-14 shrink-0 items-center gap-3 border-b border-border px-6">
    <h1 class="text-lg font-semibold tracking-tight"><span class="font-normal text-fg-muted">Rules /</span> Sample approval</h1>
    {#if liveVersion}<Pill tone="neutral">Live v{liveVersion}</Pill>{/if}
    {#if changes > 0 || draft}
      <span data-testid="draft-pill"><Pill tone="warn">Draft v{draftVersion}, {changes} {changes === 1 ? 'change' : 'changes'}</Pill></span>
    {/if}
    {#if dirty}
      <span class="text-xs text-fg-muted">Unsaved edits</span>
      <Button size="sm" variant="ghost" loading={saving} disabled={invalid} onclick={() => saveDraft()}>Save draft</Button>
    {/if}
    <div class="ml-auto flex items-center gap-2">
      <Button variant="ghost" kbd="h" onclick={openHistory}>History</Button>
      <Button variant="secondary" loading={discarding} disabled={!draft && !dirty && changes === 0} onclick={discard}>Discard</Button>
      <Button variant="primary" kbd={['⌘', '↵']} disabled={!canPublish} title={changes === 0 ? 'No changes to publish.' : replayError ? 'Replay failed. Retry before publishing.' : undefined} onclick={openPublish}>Publish v{draftVersion}</Button>
    </div>
  </header>

  <div class="flex min-h-0 flex-1">
    <section class="min-w-0 flex-1 overflow-y-auto px-7 py-5" aria-labelledby="rules-h" aria-busy={loading}>
      <div class="mb-3 flex items-baseline justify-between gap-4">
        <h2 id="rules-h" class="text-xl font-semibold tracking-tight">Evaluated top to bottom, first match wins</h2>
        {#if !loading && !loadError}<span class="shrink-0 text-sm text-fg-muted">{rules.length} {rules.length === 1 ? 'rule' : 'rules'}, then fallthrough</span>{/if}
      </div>

      {#if loading}
        <div class="flex flex-col gap-3">{#each [0, 1, 2, 3] as i (i)}<Skeleton class="h-[88px] rounded-md" />{/each}</div>
      {:else if loadError}
        <ErrorState message="Couldn't load rules. Retry" error={loadError} onretry={load} />
      {:else}
        {#if rules.length === 0}
          <div class="rounded-md border border-border bg-surface">
            <EmptyState title="No rules yet. Every request goes to your inbox. Add a first rule to auto-approve proven creators.">
              <Button variant="primary" kbd="n" onclick={addRule}>Add rule</Button>
            </EmptyState>
          </div>
        {:else}
          <ol role="list" class="flex flex-col gap-3" aria-label="Rules, first match wins">
            {#each rules as rule, i (rule.id)}
              <RuleCard
                bind:rule={rules[i]!}
                bind:nameEl={nameEls[i]}
                index={i}
                total={rules.length}
                live={liveById.get(rule.id)}
                matched={matches[i]?.matched ?? null}
                reached={matches[i]?.reached ?? null}
                expanded={expanded === i}
                lifted={lifted === i}
                onexpand={() => (expanded = i)}
                oncheckpoint={checkpoint}
                onmove={(d) => void moveRule(i, i + d)}
                onlift={() => {
                  lifted = lifted === i ? null : i;
                  announce(lifted === null ? `Dropped rule at position ${i + 1}` : `Lifted rule ${i + 1}. Use arrow keys to move, space to drop.`);
                }}
                onremove={() => removeRule(i)}
                onaddcondition={() => void addCondition(i)}
                onmovecondition={(from, to) => void moveCondition(i, from, to)}
                onremovecondition={(ci) => removeCondition(i, ci)}
                oninvalid={setInvalid}
                ondragrule={(e) => {
                  dragRule = i;
                  e.dataTransfer?.setData('application/x-seedline-rule', String(i));
                  if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
                }}
                ondroprule={(e) => {
                  if (dragRule >= 0 && dragRule !== i) {
                    e.preventDefault();
                    void moveRule(dragRule, i);
                  }
                  dragRule = -1;
                }}
              />
            {/each}
          </ol>
        {/if}
        <div class="mt-3 flex items-center gap-2">
          <Button variant="ghost" kbd="n" onclick={addRule}><Icon name="plus" size={14} /> Add rule</Button>
          <span class="flex items-center gap-1.5 text-xs text-fg-muted"><Kbd keys={['⌥', '↑↓']} /> reorder <span aria-hidden="true">·</span> <Kbd keys="F2" /> rename <span aria-hidden="true">·</span> <Kbd keys={['⌘', 'z']} /> undo</span>
        </div>
        <div class="mt-3 flex items-center gap-4 rounded-md border border-dashed border-border-strong px-5 py-3.5">
          <span class="label">Fallthrough</span>
          <VerdictPill action="send_to_review" />
          <span class="text-sm text-fg-muted">Anything no rule matched goes to the Requests inbox.</span>
          {#if replay}<span class="num ml-auto text-sm text-fg-muted">{count(replay.fallthrough_matched)} fell through</span>{/if}
        </div>
      {/if}
    </section>

    <ReplayPane
      bind:this={pane}
      {replay}
      {flips}
      {pending}
      error={replayError}
      {invalid}
      {latency}
      {liveVersion}
      {draftVersion}
      bind:filter={flipFilter}
      bind:focused={flipFocus}
      expanded={flipExpanded}
      {loadingMore}
      onretry={() => retryTick++}
      onmore={moreFlips}
      onopen={(f) => openCreator(f.creator.id, flips.map((x) => x.creator.id))}
    />
    <p class="sr-only" aria-live="polite">{replaySummary}</p>
  </div>
</div>

{#if publishOpen && replay}
  <Modal title="Publish v{draftVersion}?" onclose={() => (publishOpen = false)}>
    <form id="publish-form" onsubmit={publish} class="flex flex-col gap-4" novalidate>
      <p class="text-sm text-fg-muted">Publishing makes this draft live. New requests are decided by v{draftVersion} immediately.</p>
      <dl class="num grid grid-cols-[1fr_auto] gap-x-4 gap-y-1 rounded-md border border-border p-3 text-sm">
        <dt class="font-sans text-fg-muted">Approved (90d)</dt><dd>{count(replay.before.approved)} → {count(replay.after.approved)}</dd>
        <dt class="font-sans text-fg-muted">Sample spend</dt><dd>{money(replay.before.sample_spend_cents)} → {money(replay.after.sample_spend_cents)}</dd>
        <dt class="font-sans text-fg-muted">Attributed GMV</dt><dd>{money(replay.before.attributed_gmv_cents)} → {money(replay.after.attributed_gmv_cents)}</dd>
        <dt class="font-sans text-fg-muted">ROI</dt><dd>{bps(replay.before.roi_bps, 'roi')} → {bps(replay.after.roi_bps, 'roi')}</dd>
        <dt class="font-sans text-fg-muted">Changes</dt><dd>{changes}</dd>
      </dl>
      <Input label="Change note" placeholder="Lower follower floor to 20k for reliable posters" maxlength={140} bind:value={note} error={noteError} required />
    </form>
    {#snippet footer()}
      <Button data-autofocus onclick={() => (publishOpen = false)}>Cancel</Button>
      <Button variant="primary" type="submit" form="publish-form" loading={publishing}>Publish v{draftVersion}</Button>
    {/snippet}
  </Modal>
{/if}

{#if historyOpen}
  <Modal title="Rule history" width="max-w-[36rem]" onclose={() => (historyOpen = false)}>
    {#if versionsError}
      <ErrorState message="Couldn't load history. Retry" error={versionsError} onretry={openHistory} />
    {:else if !versions}
      <div class="flex flex-col gap-2" aria-busy="true"><Skeleton class="h-12" /><Skeleton class="h-12" /><Skeleton class="h-12" /></div>
    {:else if versions.length === 0}
      <p class="py-6 text-center text-sm text-fg-muted">Nothing published yet. Your first publish becomes v1.</p>
    {:else}
      <ol class="flex max-h-[60vh] flex-col divide-y divide-border overflow-y-auto">
        {#each versions as v (v.version)}
          <li class="flex items-center gap-3 py-2.5">
            <span class="num w-10 text-sm font-semibold">v{v.version}</span>
            <div class="min-w-0 flex-1">
              <p class="truncate text-sm">{v.note ?? 'No note'}</p>
              <p class="text-xs text-fg-muted">{v.author} · <span class="num">{dateTime(v.published_at)}</span> · {v.rule_count} rules</p>
            </div>
            {#if v.status === 'live'}<Pill tone="success">Live</Pill>{/if}
            <Button size="sm" loading={restoring === v.version} onclick={() => restore(v.version)}>Restore as draft</Button>
          </li>
        {/each}
      </ol>
    {/if}
    {#snippet footer()}<Button data-autofocus onclick={() => (historyOpen = false)}>Close</Button>{/snippet}
  </Modal>
{/if}
