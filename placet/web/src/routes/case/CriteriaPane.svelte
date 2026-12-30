<script lang="ts">
  import { tick } from 'svelte';
  import type { CaseState, Row } from './state.svelte';
  import type { CriterionResult, Finding } from '../../lib/api/types';
  import { session } from '../../lib/stores/session.svelte';
  import { CRITERION, groupRuleLabel } from '../../lib/labels';
  import StatusPill from '../../lib/components/StatusPill.svelte';
  import Kbd from '../../lib/components/Kbd.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Glyph from '../../lib/components/Glyph.svelte';
  import Textarea from '../../lib/components/Textarea.svelte';

  // Criteria tree (role="tree", flat rows with aria-level, roving tabindex over leaves).
  let { s }: { s: CaseState } = $props();
  let treeEl: HTMLElement | null = $state(null);
  let reasonEl: HTMLTextAreaElement | null = $state(null);

  export function focusCurrent() {
    void tick().then(() => {
      const el = treeEl?.querySelector<HTMLElement>(`[data-leaf="${s.focusedKey}"]`);
      el?.focus({ preventScroll: true });
      el?.scrollIntoView({ block: 'nearest' });
    });
  }
  export function focusReason() {
    void tick().then(() => reasonEl?.focus());
  }

  function rollup(r: Extract<Row, { kind: 'group' }>): string {
    const g = s.groups.get(r.key);
    if (!g) return '';
    if (g.rule === 'any_of') return CRITERION[g.status].label.toLowerCase();
    if (g.rule === 'at_least') return `${g.met} of ${g.n ?? 1} met`;
    return `${g.met} of ${g.total} met`;
  }

  function docTitle(id: number): string {
    return s.detail?.documents.find((d) => d.id === id)?.title ?? 'Document';
  }
  function short(q: string): string {
    return q.length > 40 ? `${q.slice(0, 39).trimEnd()}…` : q;
  }
  function addedBy(f: Finding): string {
    if (!f.added_by) return 'Not saved yet';
    return f.added_by.id === session.user?.id ? 'Added by you' : `Added by ${f.added_by.name}`;
  }
  function isActive(f: Finding): boolean {
    const a = s.active;
    return Boolean(a && a.docId === f.document_id && a.start === f.start && a.end === f.end);
  }

  function onLeafKey(e: KeyboardEvent) {
    if (e.target !== e.currentTarget) return;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      s.moveFocus(e.key === 'ArrowDown' ? 1 : -1);
      focusCurrent();
    }
  }

  function drop(e: DragEvent, key: string) {
    e.preventDefault();
    void s.attach(key);
  }
</script>

{#snippet leaf(r: Extract<Row, { kind: 'leaf' }>, c: CriterionResult)}
  {@const focused = s.focusedKey === r.key}
  {@const draft = s.draft?.key === r.key ? s.draft : null}
  <li
    role="treeitem"
    aria-level={r.depth + 1}
    aria-selected={focused}
    tabindex={focused ? 0 : -1}
    data-leaf={r.key}
    class="border-b border-line py-2 pr-4 outline-none {focused ? 'bg-surface-2 outline-1 -outline-offset-1 outline-accent' : ''} {s.dropKey === r.key ? 'u-drop' : ''}"
    style="padding-left: {16 + Math.max(0, r.depth - 1) * 16}px"
    onclick={() => (s.focusedKey = r.key)}
    onkeydown={onLeafKey}
    ondragover={(e) => {
      if (!s.dragging || !s.editable) return;
      e.preventDefault();
      s.dropKey = r.key;
    }}
    ondragleave={() => {
      if (s.dropKey === r.key) s.dropKey = null;
    }}
    ondrop={(e) => drop(e, r.key)}
  >
    <div class="flex items-center gap-2">
      {#if c.number <= 9}<Kbd>{c.number}</Kbd>{:else}<span class="num w-[18px] text-center text-xs text-ink-3">{c.number}</span>{/if}
      <span class="min-w-0 flex-1 font-medium text-ink">{r.text}</span>
      <StatusPill status={c.status} overridden={c.override != null} />
    </div>
    {#if c.findings.length}
      <div class="mt-1 ml-7 flex flex-wrap gap-2">
        {#each c.findings as f (`${f.document_id}-${f.start}-${f.end}-${f.kind}`)}
          <span class="inline-flex max-w-full items-center">
            <button
              type="button"
              class="u-chip {f.kind === 'reviewer' ? 'u-chip-mine' : ''} {isActive(f) ? 'outline-2 outline-accent' : ''}"
              title={f.rule}
              onclick={(e) => {
                e.stopPropagation();
                s.focusedKey = r.key;
                s.showFinding(f);
              }}
            >
              {#if f.kind === 'negated'}<b class="font-semibold text-danger-ink">Negated:</b>{/if}
              <span class="truncate">“{short(f.quote)}”</span>
              <span class="u-chip-src">{docTitle(f.document_id)}{f.kind === 'reviewer' ? ` · ${addedBy(f)}` : ''}</span>
            </button>
            {#if f.kind === 'reviewer' && f.attachment_id != null && s.editable}
              {@const aid = f.attachment_id}
              <button
                type="button"
                class="u-btn u-btn-ghost ml-0.5 h-6 w-6 px-0"
                aria-label="Remove evidence"
                title="Remove evidence"
                onclick={(e) => {
                  e.stopPropagation();
                  void s.removeEvidence(aid);
                }}><Glyph name="cross" /></button
              >
            {/if}
          </span>
        {/each}
      </div>
    {/if}
    {#if c.override && !draft}
      <p class="mt-1 ml-7 text-xs text-ink-2">
        Engine result: {CRITERION[c.engine_status].label}. Reason: {c.override.reason}
        <span class="text-ink-3">({c.override.by.name})</span>
      </p>
    {/if}
    {#if focused}
      <div class="mt-2 ml-7 flex flex-wrap items-center justify-between gap-2">
        <p class="text-xs text-ink-2">{c.explanation}</p>
        {#if s.editable && !draft}
          <div class="flex gap-2">
            {#if c.override}
              <Button size="sm" onclick={() => s.clearOverride(r.key)}>Clear override</Button>
            {/if}
            {#if !(c.override?.status === 'met')}
              <Button size="sm" onclick={() => { s.startOverride(r.key, 'met'); focusReason(); }}>Mark met <Kbd>m</Kbd></Button>
            {/if}
            {#if !(c.override?.status === 'not_met')}
              <Button size="sm" onclick={() => { s.startOverride(r.key, 'not_met'); focusReason(); }}>Mark not met <Kbd>x</Kbd></Button>
            {/if}
          </div>
        {/if}
      </div>
    {/if}
    {#if draft}
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        class="mt-2 ml-7 flex flex-col gap-2 rounded-md border border-line bg-surface p-3"
        onclick={(e) => e.stopPropagation()}
        onkeydown={(e) => {
          if (e.key === 'Escape') {
            e.stopPropagation();
            s.cancelOverride();
            focusCurrent();
          } else if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
            e.preventDefault();
            void s.saveOverride();
          }
        }}
      >
        <Textarea label="Reason for override" rows={2} bind:value={draft.reason} bind:el={reasonEl} error={draft.error} required />
        <div class="flex justify-end gap-2">
          <Button size="sm" variant="ghost" onclick={() => { s.cancelOverride(); focusCurrent(); }}>Cancel</Button>
          <Button size="sm" variant="primary" loading={draft.saving} onclick={() => s.saveOverride()}>Save override</Button>
        </div>
      </div>
    {/if}
  </li>
{/snippet}

<section aria-label="Criteria" class="flex min-h-0 flex-1 flex-col border-l border-line bg-surface">
  <div class="min-h-0 flex-1 overflow-y-auto">
    {#if s.detail && !s.hasFindings}
      <p class="m-4 rounded-md bg-warn-soft px-3 py-2 text-xs text-warn-ink">
        No evidence found in these documents. Select text to assign it, or request information.
      </p>
    {/if}
    <ul role="tree" aria-label="Policy criteria" bind:this={treeEl}>
      {#each s.rows as r (r.key)}
        {#if r.kind === 'group'}
          <li
            role="treeitem"
            aria-level={r.depth + 1}
            aria-expanded="true"
            aria-selected="false"
            class="flex h-9 items-end justify-between gap-2 border-b border-line-strong pb-2 pr-4 font-semibold"
            style="padding-left: {16 + Math.max(0, r.depth - 1) * 16}px"
          >
            <span>{groupRuleLabel(r.node.rule, r.node.n)}</span>
            <span class="font-normal text-ink-2">{rollup(r)}</span>
          </li>
        {:else}
          {@const c = s.criteria.get(r.key)}
          {#if c}{@render leaf(r, c)}{/if}
        {/if}
      {/each}
    </ul>
    {#if s.detail}
      <p class="px-4 py-3 text-xs text-ink-3">{s.detail.policy.disclaimer}</p>
    {/if}
  </div>
</section>
