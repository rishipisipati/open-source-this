<script lang="ts">
  import { tick } from 'svelte';
  import type { S } from '../../lib/api/client';
  import type { Studio } from './studio.svelte';
  import { cleanAction } from './studio.svelte';
  import Icon from '../../lib/ui/Icon.svelte';
  import Switch from '../../lib/ui/Switch.svelte';
  import OutcomeChip from '../../lib/ui/OutcomeChip.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Popover from '../../lib/ui/Popover.svelte';
  import EmptyState from '../../lib/ui/EmptyState.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import ConditionEditor from './ConditionEditor.svelte';
  import ActionEditor from './ActionEditor.svelte';
  import { condText, condSpoken } from './conditions';
  import { toasts } from '../../lib/stores/toast.svelte';
  import { uuid, actionLabel } from '../../lib/util';

  let { studio, matchedRuleId = null, matchedDefault = false }: { studio: Studio; matchedRuleId?: string | null; matchedDefault?: boolean } = $props();

  type Pop =
    | { kind: 'cond'; ruleId: string; idx: number | null; anchor: HTMLElement }
    | { kind: 'action'; ruleId: string | null; anchor: HTMLElement }
    | { kind: 'menu'; ruleId: string; anchor: HTMLElement };
  let pop = $state<Pop | null>(null);
  let focusIdx = $state(0);
  let renaming = $state<string | null>(null);
  let renameText = $state('');
  let live = $state('');
  let grab = $state<{ id: string; origin: number } | null>(null);
  let drag = $state<{ id: string; from: number; over: number } | null>(null);
  let rowEls: HTMLElement[] = $state([]);

  const n = $derived(studio.rules.length);

  function announce(msg: string) {
    live = '';
    setTimeout(() => (live = msg), 30);
  }
  async function focusRow(i: number) {
    focusIdx = Math.max(0, Math.min(n - 1, i));
    await tick();
    rowEls[focusIdx]?.focus();
  }
  async function moveRule(from: number, to: number, refocus: 'row' | 'handle' = 'row') {
    const r = studio.rules[from];
    if (!r || !studio.move(from, to)) return;
    announce(`${r.name} moved to position ${to + 1} of ${n}.`);
    focusIdx = to;
    await tick();
    if (refocus === 'row') rowEls[to]?.focus();
    else rowEls[to]?.querySelector<HTMLElement>('[data-handle]')?.focus();
  }
  function setEnabled(i: number, v: boolean) {
    const name = studio.rules[i]?.name;
    studio.edit((r) => {
      r[i]!.enabled = v;
    });
    announce(`${name} ${v ? 'on' : 'off'}.`);
  }
  function remove(i: number) {
    const r = studio.rules[i];
    if (!r) return;
    studio.edit((rs) => rs.filter((_, j) => j !== i));
    toasts.success(`Rule “${r.name}” deleted.`, { label: 'Undo', run: () => studio.undo() });
    if (n > 1) void focusRow(Math.min(i, n - 2));
  }
  export async function addRule(at?: number) {
    const rule = studio.newRule();
    const pos = at ?? n;
    studio.edit((rs) => {
      rs.splice(pos, 0, rule);
    });
    await tick();
    focusIdx = pos;
    startRename(rule);
  }
  function duplicate(i: number) {
    const r = studio.rules[i]!;
    studio.edit((rs) => {
      rs.splice(i + 1, 0, { ...JSON.parse(JSON.stringify(r)), id: uuid(), name: `${r.name} (copy)` });
    });
    pop = null;
  }
  async function startRename(r: S['Rule']) {
    renaming = r.id;
    renameText = r.name;
    await tick();
    const el = document.getElementById(`rename-${r.id}`) as HTMLInputElement | null;
    el?.focus();
    el?.select();
  }
  function commitRename(i: number) {
    const t = renameText.trim();
    const id = renaming;
    renaming = null;
    if (t && t !== studio.rules[i]?.name) {
      studio.edit((r) => {
        r[i]!.name = t.slice(0, 80);
      });
    }
    if (id) void focusRow(i);
  }

  export function focusFirst() {
    void focusRow(focusIdx);
  }

  function rowKey(e: KeyboardEvent, i: number) {
    const r = studio.rules[i]!;
    const onRow = e.target === e.currentTarget;
    const onHandle = (e.target as HTMLElement).dataset.handle !== undefined;
    if (e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault();
      void moveRule(i, e.key === 'ArrowUp' ? i - 1 : i + 1, onHandle ? 'handle' : 'row');
      return;
    }
    if (onHandle && grab) {
      if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
        e.preventDefault();
        void moveRule(i, e.key === 'ArrowUp' ? i - 1 : i + 1, 'handle');
      } else if (e.key === ' ' || e.key === 'Enter') {
        e.preventDefault();
        announce(`${r.name} dropped at position ${i + 1} of ${n}.`);
        grab = null;
      } else if (e.key === 'Escape') {
        e.preventDefault();
        e.stopPropagation();
        const origin = grab.origin;
        grab = null;
        if (origin !== i) void moveRule(i, origin, 'handle');
        announce(`Reorder cancelled. ${r.name} is back at position ${origin + 1}.`);
      }
      return;
    }
    if (onHandle && e.key === ' ') {
      e.preventDefault();
      grab = { id: r.id, origin: i };
      announce(`${r.name} grabbed, position ${i + 1} of ${n}. Use arrow keys to move, Space to drop, Escape to cancel.`);
      return;
    }
    if (!onRow) return;
    if (e.ctrlKey || e.metaKey) return;
    switch (e.key) {
      case 'ArrowDown':
        e.preventDefault();
        void focusRow(i + 1);
        break;
      case 'ArrowUp':
        e.preventDefault();
        void focusRow(i - 1);
        break;
      case 'Enter': {
        e.preventDefault();
        const a = rowEls[i]?.querySelector<HTMLElement>('[data-action-chip]');
        if (a) pop = { kind: 'action', ruleId: r.id, anchor: a };
        break;
      }
      case 'F2':
        e.preventDefault();
        void startRename(r);
        break;
      case 'Delete':
      case 'Backspace':
        e.preventDefault();
        remove(i);
        break;
      case 'e':
      case 'E':
        e.preventDefault();
        setEnabled(i, !r.enabled);
        break;
      case 'n':
      case 'N':
        e.preventDefault();
        void addRule(i + 1);
        break;
    }
  }

  // ---- pointer drag -----------------------------------------------------
  function dragStart(e: PointerEvent, i: number) {
    if (e.button !== 0) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    drag = { id: studio.rules[i]!.id, from: i, over: i };
  }
  function dragMove(e: PointerEvent) {
    if (!drag) return;
    let over = n;
    for (let j = 0; j < n; j++) {
      const rect = rowEls[j]?.getBoundingClientRect();
      if (rect && e.clientY < rect.top + rect.height / 2) {
        over = j;
        break;
      }
    }
    drag.over = over;
  }
  function dragEnd() {
    if (!drag) return;
    const { from, over } = drag;
    drag = null;
    const to = over > from ? over - 1 : over;
    if (to !== from) void moveRule(from, to);
  }
  function dragKey(e: KeyboardEvent) {
    if (drag && e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      drag = null;
      announce('Reorder cancelled.');
    }
  }

  const TAG: Partial<Record<S['Change']['kind'], string>> = { added: 'New', moved: 'Moved', edited: 'Edited', enabled: 'Edited', disabled: 'Edited' };
  const popRule = $derived(pop && pop.ruleId ? studio.rules.find((r) => r.id === pop!.ruleId) : null);
  const popIdx = $derived(pop && pop.ruleId ? studio.rules.findIndex((r) => r.id === pop!.ruleId) : -1);
  const defaultChanged = $derived(studio.changes.some((c) => c.kind === 'default_changed'));
</script>

<svelte:window onkeydown={dragKey} />

<p class="sr-only" aria-live="assertive">{live}</p>
<p id="reorder-hint" class="sr-only">Press Alt and arrow keys to move. Or press Space to grab, arrow keys to move, Space to drop.</p>

{#if studio.loading}
  <div class="space-y-2 p-3" aria-busy="true">
    {#each Array(5) as _, i (i)}<Skeleton class="h-16 w-full rounded-md" />{/each}
    <p class="sr-only">Loading rules</p>
  </div>
{:else}
  {#if n === 0}
    <EmptyState message="No rules yet. Without rules, everyone is denied by the default rule.">
      <Button variant="primary" onclick={() => addRule()}>Add rule</Button>
    </EmptyState>
  {/if}
  <div role="list" aria-label="Rules, in priority order" class="space-y-2 p-3">
    {#each studio.rules as rule, i (rule.id)}
      {@const tags = [...new Set(studio.changeFor(rule.id).map((k) => TAG[k]).filter(Boolean))]}
      {@const changed = tags.length > 0}
      {@const matched = matchedRuleId === rule.id}
      {@const used = rule.conditions.map((c) => c.field)}
      {#if drag && drag.over === i && drag.from !== i && drag.from !== i - 1}<div class="h-0.5 rounded-full bg-accent" aria-hidden="true"></div>{/if}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <div
        bind:this={rowEls[i]}
        role="listitem"
        tabindex={focusIdx === i ? 0 : -1}
        aria-label="{i + 1}. {rule.name}{rule.enabled ? '' : ' (off)'}{matched ? ', matched by simulation' : ''}"
        data-rule-id={rule.id}
        onkeydown={(e) => rowKey(e, i)}
        onfocusin={() => (focusIdx = i)}
        class="relative flex gap-2 rounded-md border bg-raised p-3 outline-offset-2 transition-shadow
          {matched ? 'border-accent ring-2 ring-accent' : 'border-border'}
          {changed ? 'before:absolute before:inset-y-[-1px] before:left-[-1px] before:w-[3px] before:rounded-l-md before:bg-changed' : ''}
          {drag?.id === rule.id ? 'scale-[1.01] shadow-md' : ''}
          {rule.enabled ? '' : 'border-dashed bg-surface'}
          {grab?.id === rule.id ? 'shadow-md ring-2 ring-accent/60' : ''}"
      >
        <div class="flex shrink-0 items-start gap-1 pt-0.5">
          <button
            type="button"
            data-handle
            class="flex h-6 w-6 touch-none items-center justify-center rounded-sm text-faint hover:bg-sunken hover:text-fg {drag ? 'cursor-grabbing' : 'cursor-grab'}"
            aria-roledescription="sortable"
            aria-label="Reorder {rule.name}"
            aria-describedby="reorder-hint"
            aria-pressed={grab?.id === rule.id}
            onpointerdown={(e) => dragStart(e, i)}
            onpointermove={dragMove}
            onpointerup={dragEnd}
            onpointercancel={() => (drag = null)}
          ><Icon name="grip" size={14} /></button>
          <span class="w-4 pt-0.5 text-center font-mono text-xs text-faint">{i + 1}</span>
        </div>

        <div class="min-w-0 flex-1 {rule.enabled ? '' : 'text-muted'}">
          <div class="flex flex-wrap items-start gap-x-2 gap-y-1">
            <div class="min-w-[12rem] flex-1">
          {#if renaming === rule.id}
            <label class="sr-only" for="rename-{rule.id}">Rule name</label>
            <input
              id="rename-{rule.id}"
              class="field h-7 font-semibold"
              maxlength="80"
              bind:value={renameText}
              onkeydown={(e) => {
                e.stopPropagation();
                if (e.key === 'Enter') { e.preventDefault(); commitRename(i); }
                if (e.key === 'Escape') { e.preventDefault(); renaming = null; void focusRow(i); }
              }}
              onblur={() => renaming === rule.id && commitRename(i)}
            />
          {:else}
            <p class="break-words text-[15px] font-semibold leading-6" title="{rule.name} (double-click or F2 to rename)" ondblclick={() => startRename(rule)}>{rule.name}</p>
          {/if}
            </div>
        <div class="flex shrink-0 items-center gap-2">
          <button type="button" data-action-chip class="rounded-sm" aria-label="Edit action: {actionLabel(rule.action)}" onclick={(e) => (pop = { kind: 'action', ruleId: rule.id, anchor: e.currentTarget })}>
            <OutcomeChip outcome={rule.action.type} factor={rule.action.factor} frequency={rule.action.frequency} hours={rule.action.hours} class="h-6 text-xs" />
          </button>
          <Switch checked={rule.enabled} label="Enable {rule.name}" onchange={(v) => setEnabled(i, v)} />
          <button type="button" class="flex h-6 w-6 items-center justify-center rounded-sm text-muted hover:bg-sunken hover:text-fg" aria-label="More actions for {rule.name}" aria-haspopup="menu" onclick={(e) => (pop = { kind: 'menu', ruleId: rule.id, anchor: e.currentTarget })}><Icon name="more" size={14} /></button>
        </div>
          </div>
          <div class="mt-1.5 flex flex-wrap items-center gap-1.5">
            {#each rule.conditions as c, ci (c.field)}
              <button
                type="button"
                class="inline-flex min-h-6 max-w-full items-center break-words rounded-sm border border-border bg-sunken px-2 py-0.5 text-left font-mono text-xs text-muted hover:border-border-strong hover:text-fg"
                aria-label="Edit condition {condText(c)}"
                title={condSpoken(c)}
                onclick={(e) => (pop = { kind: 'cond', ruleId: rule.id, idx: ci, anchor: e.currentTarget })}
              >{condText(c)}</button>
            {:else}
              <span class="font-mono text-xs text-faint">every request</span>
            {/each}
            {#if rule.conditions.length < 6}
              <button type="button" class="inline-flex h-6 items-center gap-1 rounded-sm px-1.5 text-xs text-muted hover:bg-sunken hover:text-fg" aria-label="Add condition to {rule.name}" onclick={(e) => (pop = { kind: 'cond', ruleId: rule.id, idx: null, anchor: e.currentTarget })}><Icon name="plus" size={12} />Condition</button>
            {/if}
            {#each tags as t (t)}<Badge tone="changed">{t}</Badge>{/each}
            {#if !rule.enabled}<Badge>Off</Badge>{/if}
            {#if matched}<Badge tone="accent">Matched</Badge>{/if}
          </div>
          {#if used.length !== new Set(used).size}<p class="mt-1 text-xs text-danger">Each field can appear once per rule.</p>{/if}
        </div>

      </div>
    {/each}
    {#if drag && drag.over === n && drag.from !== n - 1}<div class="h-0.5 rounded-full bg-accent" aria-hidden="true"></div>{/if}

    <!-- Fixed default rule -->
    <div
      class="relative flex items-center gap-2 rounded-md border border-dashed bg-surface p-3 {matchedDefault ? 'border-accent ring-2 ring-accent' : 'border-border-strong'}
        {defaultChanged ? 'before:absolute before:inset-y-[-1px] before:left-[-1px] before:w-[3px] before:rounded-l-md before:bg-changed' : ''}"
      aria-label="{n + 1}. Default rule, always last"
      role="listitem"
    >
      <span class="w-[52px] pl-7 text-center font-mono text-xs text-faint">{n + 1}</span>
      <div class="min-w-0 flex-1">
        <p class="text-[15px] font-semibold">Default rule</p>
        <p class="text-sm text-muted">Applies when no rule above matches{#if defaultChanged} · <span class="text-changed">Edited</span>{/if}{#if matchedDefault} · <span class="text-accent">Matched</span>{/if}</p>
      </div>
      <button type="button" class="rounded-sm" aria-label="Edit default action: {actionLabel(studio.defaultAction)}" onclick={(e) => (pop = { kind: 'action', ruleId: null, anchor: e.currentTarget })}>
        <OutcomeChip outcome={studio.defaultAction.type} factor={studio.defaultAction.factor} frequency={studio.defaultAction.frequency} hours={studio.defaultAction.hours} class="h-6 text-xs" />
      </button>
    </div>
  </div>
{/if}

{#if pop}
  {#if pop.kind === 'cond' && popRule}
    {@const p = pop}
    {@const r = popRule}
    {@const idx = popIdx}
    <Popover anchor={p.anchor} label={p.idx === null ? 'Add condition' : 'Edit condition'} onclose={() => (pop = null)}>
      <ConditionEditor
        initial={p.idx === null ? null : r.conditions[p.idx]!}
        usedFields={r.conditions.map((c) => c.field)}
        oncancel={() => (pop = null)}
        onremove={p.idx === null ? undefined : () => { studio.edit((rs) => { rs[idx]!.conditions.splice(p.idx!, 1); }); pop = null; }}
        onapply={(c) => {
          studio.edit((rs) => {
            if (p.idx === null) rs[idx]!.conditions.push(c);
            else rs[idx]!.conditions[p.idx] = c;
          });
          pop = null;
        }}
      />
    </Popover>
  {:else if pop.kind === 'action'}
    {@const p = pop}
    {@const idx = popIdx}
    <Popover anchor={p.anchor} label={p.ruleId ? 'Edit action' : 'Edit default action'} onclose={() => (pop = null)}>
      <ActionEditor
        initial={p.ruleId ? studio.rules[idx]!.action : studio.defaultAction}
        oncancel={() => (pop = null)}
        onapply={(a) => {
          if (p.ruleId) studio.edit((rs) => { rs[idx]!.action = cleanAction(a); });
          else studio.edit(() => {}, { defaultAction: a });
          pop = null;
        }}
      />
    </Popover>
  {:else if pop.kind === 'menu' && popRule}
    {@const idx = popIdx}
    <Popover anchor={pop.anchor} label="Rule actions" width={200} dialog={false} onclose={() => (pop = null)}>
      <div role="menu" aria-label="Rule actions" class="-m-2 flex flex-col">
        <button role="menuitem" type="button" class="rounded-sm px-3 py-1.5 text-left text-sm hover:bg-sunken" onclick={() => { const r = studio.rules[idx]; pop = null; if (r) void startRename(r); }}>Rename <span class="kbd ml-1">F2</span></button>
        <button role="menuitem" type="button" class="rounded-sm px-3 py-1.5 text-left text-sm hover:bg-sunken" onclick={() => duplicate(idx)}>Duplicate</button>
        <button role="menuitem" type="button" class="rounded-sm px-3 py-1.5 text-left text-sm hover:bg-sunken" onclick={() => { pop = null; void addRule(idx + 1); }}>Add rule below <span class="kbd ml-1">N</span></button>
        <button role="menuitem" type="button" class="rounded-sm px-3 py-1.5 text-left text-sm text-danger hover:bg-danger-bg" onclick={() => { pop = null; remove(idx); }}>Delete</button>
      </div>
    </Popover>
  {/if}
{/if}
