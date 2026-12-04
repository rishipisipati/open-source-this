<script lang="ts">
  import { domainDot } from '../../lib/session.svelte';
  import { f2, levelLabel } from '../../lib/format';
  import Icon from '../../lib/components/Icon.svelte';
  import Input from '../../lib/components/Input.svelte';
  import Select from '../../lib/components/Select.svelte';
  import Skeleton from '../../lib/components/Skeleton.svelte';
  import Button from '../../lib/components/Button.svelte';
  import type { BuilderState } from './builder.svelte';

  let { b, ondragitem }: { b: BuilderState; ondragitem: (id: number | null) => void } = $props();
  let active = $state(0);
  let listEl = $state<HTMLElement | null>(null);
  let qTimer: ReturnType<typeof setTimeout> | undefined;

  export function focus() {
    listEl?.focus();
  }

  const activeItem = $derived(b.bank[active]);

  function warning(id: number): { text: string; tone: 'danger' | 'warning' } | null {
    const it = b.items.get(id);
    if (!it || b.idSet.has(id)) return null;
    const en = b.enemiesOnForm(id);
    if (en.length) return { text: `enemy of ${b.code(en[0])}`, tone: 'danger' };
    if (it.over_exposed) return { text: 'over-exposed', tone: 'warning' };
    if (it.status !== 'approved') return { text: it.status === 'in_review' ? 'in review' : it.status, tone: 'warning' };
    return null;
  }

  function move(d: number) {
    if (!b.bank.length) return;
    active = Math.max(0, Math.min(b.bank.length - 1, active + d));
    listEl?.querySelector(`[data-bank-index="${active}"]`)?.scrollIntoView({ block: 'nearest' });
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === 'j' || e.key === 'ArrowDown') {
      e.preventDefault();
      move(1);
    } else if (e.key === 'k' || e.key === 'ArrowUp') {
      e.preventDefault();
      move(-1);
    } else if ((e.key === 'a' || e.key === 'Enter') && activeItem) {
      e.preventDefault();
      if (b.add(activeItem.id)) move(1);
    } else if (e.key === 'Home') {
      e.preventDefault();
      active = 0;
      move(0);
    } else if (e.key === 'End') {
      e.preventDefault();
      active = b.bank.length - 1;
      move(0);
    }
  }
  $effect(() => {
    if (active >= b.bank.length) active = Math.max(0, b.bank.length - 1);
  });
  const domainOptions = $derived(b.domains.map((d) => ({ value: d.id, label: d.name })));
  const levelOptions = $derived((b.blueprint?.levels ?? []).map((l) => ({ value: l, label: levelLabel(l) })));
  const chip = 'h-7 rounded-pill border px-3 text-xs font-semibold transition-colors';
  const on = 'border-accent bg-accent-soft text-accent-fg';
  const off = 'border-border bg-surface-2 text-fg-muted hover:border-border-strong';
</script>

<section aria-label="Item bank" class="flex min-h-0 flex-col border-r border-border bg-surface">
  <div class="flex flex-col gap-3 border-b border-border px-4 pt-4 pb-3">
    <h2 class="caps">Bank · <span class="num">{b.bankState === 'ready' ? b.bankTotal : '…'}</span> {b.approvedOnly ? 'approved' : 'items'}</h2>
    <Input
      label="Search bank"
      hideLabel
      placeholder="Search stems or IDs"
      kbdHint="/"
      data-search
      bind:value={b.q}
      oninput={() => {
        clearTimeout(qTimer);
        qTimer = setTimeout(() => void b.loadBank(), 200);
      }}
      onkeydown={(e: KeyboardEvent) => {
        if (e.key === 'Enter' || e.key === 'ArrowDown') {
          e.preventDefault();
          active = 0;
          listEl?.focus();
        }
      }}
    />
    <div class="flex flex-wrap gap-1.5" role="group" aria-label="Bank filters">
      <button type="button" class="{chip} {b.approvedOnly ? on : off}" aria-pressed={b.approvedOnly} onclick={() => ((b.approvedOnly = !b.approvedOnly), b.loadBank())}>Approved</button>
      <Select variant="chip" label="Domain" options={domainOptions} placeholder="Domain" active={b.domainFilter !== ''} bind:value={b.domainFilter} onchange={() => b.loadBank()} />
      <Select variant="chip" label="Level" options={levelOptions} placeholder="Level" active={b.levelFilter !== ''} bind:value={b.levelFilter} onchange={() => b.loadBank()} />
      <button type="button" class="{chip} {b.hideOverExposed ? on : off}" aria-pressed={b.hideOverExposed} onclick={() => ((b.hideOverExposed = !b.hideOverExposed), b.loadBank())}
        >Hide over-exposed</button
      >
    </div>
  </div>
  <div class="flex h-8 shrink-0 items-center border-b border-border px-4 text-2xs font-semibold text-fg-muted" aria-hidden="true">
    <span class="flex-1"></span><span class="w-11 text-right">p</span><span class="w-12 text-right">r<sub>pb</sub></span><span class="w-10"></span>
  </div>
  {#if b.bankState === 'loading' && b.bank.length === 0}
    <div class="flex flex-col gap-4 p-4" aria-busy="true" aria-label="Loading bank">
      {#each [0, 1, 2, 3, 4, 5] as i (i)}<div class="flex flex-col gap-1.5"><Skeleton w="30%" /><Skeleton w="90%" /></div>{/each}
    </div>
  {:else if b.bankState === 'error'}
    <div class="p-4 text-sm text-danger-fg" role="alert">
      Could not load the bank. <Button size="sm" onclick={() => b.loadBank()}>Retry</Button>
    </div>
  {:else if b.bank.length === 0}
    <p class="p-4 text-sm text-fg-muted">No bank items match these filters.</p>
  {:else}
    <ul
      bind:this={listEl}
      role="listbox"
      tabindex="0"
      aria-label="Bank items. j and k move, a adds to the form."
      aria-activedescendant={activeItem ? `bank-opt-${activeItem.id}` : undefined}
      class="min-h-0 flex-1 overflow-y-auto outline-none focus-visible:shadow-[inset_0_0_0_2px_var(--ring)] {b.bankState === 'loading' ? 'opacity-60' : ''}"
      {onkeydown}
      data-pane="bank"
      data-testid="bank-list"
    >
      {#each b.bank as it, i (it.id)}
        {@const onForm = b.idSet.has(it.id)}
        {@const warn = warning(it.id)}
        {@const dom = b.domains.find((d) => d.id === it.domain_id)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li
          id="bank-opt-{it.id}"
          role="option"
          aria-selected={i === active}
          aria-disabled={onForm || !!warn}
          data-bank-index={i}
          draggable={!b.locked && !onForm}
          class="group relative flex cursor-grab items-center gap-2 border-b border-border py-2.5 pr-3 pl-4 {i === active
            ? 'bg-accent-soft before:absolute before:inset-y-0 before:left-0 before:w-0.5 before:bg-accent'
            : 'hover:bg-surface-2'} {onForm ? 'opacity-55' : ''}"
          onclick={() => (active = i)}
          ondblclick={() => b.add(it.id)}
          ondragstart={(e) => {
            e.dataTransfer?.setData('text/plain', it.code);
            if (e.dataTransfer) e.dataTransfer.effectAllowed = 'copy';
            ondragitem(it.id);
          }}
          ondragend={() => ondragitem(null)}
        >
          <div class="min-w-0 flex-1">
            <div class="flex items-center gap-2 pl-4">
              <span class="num text-xs font-medium whitespace-nowrap text-fg">{it.code}</span>
              {#if onForm}<span class="inline-flex items-center gap-0.5 text-2xs font-semibold text-accent-fg"><Icon name="check" size={12} />on form</span>{/if}
              {#if warn}<span class="inline-flex h-5 items-center rounded-pill px-2 text-2xs font-semibold whitespace-nowrap {warn.tone === 'danger' ? 'bg-danger-soft text-danger-fg' : 'bg-warning-soft text-warning-fg'}"
                  >{warn.text}</span
                >{/if}
            </div>
            <div class="mt-1 flex items-start gap-2">
              <span class="mt-1.5 size-2 shrink-0 rounded-xs {domainDot(dom?.position)}" title={dom?.name}></span>
              <p class="line-clamp-2-safe text-sm leading-snug text-fg">{it.stem_preview}</p>
            </div>
          </div>
          <span class="num w-11 text-right text-sm {it.stats_estimated ? 'text-fg-subtle italic' : 'text-fg'}">{f2(it.p)}</span>
          <span class="num w-12 text-right text-sm {it.stats_estimated ? 'text-fg-subtle italic' : 'text-fg'}">{f2(it.r_pb)}</span>
          <span class="flex w-10 justify-end">
            <!-- pointer affordance; keyboard users press a or Enter on the active option -->
            <span
              aria-hidden="true"
              title={onForm ? 'Already on the form' : warn ? 'Cannot add: ' + warn.text : 'Add to form (a)'}
              class="flex size-8 items-center justify-center rounded-md border {onForm || warn || b.locked
                ? 'border-border text-fg-subtle opacity-50'
                : 'cursor-pointer border-border-strong bg-surface text-fg hover:border-accent hover:text-accent-fg'}"
              onclick={(e) => {
                e.stopPropagation();
                active = i;
                b.add(it.id);
              }}><Icon name={onForm ? 'check' : 'plus'} /></span
            >
          </span>
        </li>
      {/each}
    </ul>
  {/if}
</section>
