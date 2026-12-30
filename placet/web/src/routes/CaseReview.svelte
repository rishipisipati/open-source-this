<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { router, link } from '../lib/router.svelte';
  import { routeParams } from './index';
  import { isTyping } from '../lib/components/rowNav';
  import { CaseState } from './case/state.svelte';
  import DocumentPane from './case/DocumentPane.svelte';
  import CriteriaPane from './case/CriteriaPane.svelte';
  import DecisionBar from './case/DecisionBar.svelte';
  import DecisionDialog from './case/DecisionDialog.svelte';
  import SlaClock from '../lib/components/SlaClock.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import Button from '../lib/components/Button.svelte';
  import Tabs from '../lib/components/Tabs.svelte';
  import { URGENCY } from '../lib/labels';
  import type { DecisionAction } from '../lib/api/types';

  const id = $derived(Number(routeParams(router.path).id));
  let s = $state(new CaseState(0));
  let docPane: ReturnType<typeof DocumentPane> | undefined = $state();
  let critPane: ReturnType<typeof CriteriaPane> | undefined = $state();
  let narrow = $state(false);
  let pane = $state<'documents' | 'criteria'>('documents');

  $effect(() => {
    const n = id;
    const next = new CaseState(Number.isFinite(n) && n > 0 ? n : 0);
    untrack(() => {
      if (next.id === 0) {
        next.loading = false;
        next.notFound = true;
      } else void next.load();
    });
    s = next;
  });

  onMount(() => {
    const mq = window.matchMedia('(max-width: 999px)');
    narrow = mq.matches;
    const on = (e: MediaQueryListEvent) => (narrow = e.matches);
    mq.addEventListener('change', on);
    return () => mq.removeEventListener('change', on);
  });

  const d = $derived(s.detail);
  const KEY_ACTION: Record<string, DecisionAction> = { a: 'approve', r: 'route_to_physician', i: 'request_info', d: 'deny' };

  function onkeydown(e: KeyboardEvent) {
    if (e.defaultPrevented || e.metaKey || e.ctrlKey || e.altKey || !d) return;
    if (isTyping(e) || document.querySelector('[aria-modal="true"]')) return;
    if (docPane?.selectKey(e)) {
      e.preventDefault();
      return;
    }
    const k = e.key;
    if (/^[1-9]$/.test(k)) {
      const c = s.leaves.find((x) => x.number === Number(k));
      if (!c) return;
      e.preventDefault();
      if (s.pending && s.editable) {
        void s.attach(c.key);
        docPane?.exitSelectMode();
      } else {
        s.focusedKey = c.key;
        critPane?.focusCurrent();
      }
      return;
    }
    if (k === 'Escape') {
      e.preventDefault();
      if (docPane?.exitSelectMode() || s.pending) {
        s.clearSelection();
      } else if (s.draft) {
        s.cancelOverride();
      } else if (s.active) {
        s.active = null;
      } else {
        router.go('/');
      }
      return;
    }
    if (k === 'j' || k === 'k') {
      e.preventDefault();
      s.moveFocus(k === 'j' ? 1 : -1);
      critPane?.focusCurrent();
    } else if (k === 'Enter' || k === 'e') {
      if ((e.target as HTMLElement).closest('button, a, [role="tab"]')) return;
      e.preventDefault();
      s.nextFinding();
    } else if (k === '[' || k === ']') {
      e.preventDefault();
      const n = d.documents.length;
      if (n) {
        s.docIndex = (s.docIndex + (k === ']' ? 1 : -1) + n) % n;
        s.clearSelection();
      }
    } else if (k === 's') {
      e.preventDefault();
      if (narrow) pane = 'documents';
      docPane?.enterSelectMode();
    } else if ((k === 'm' || k === 'x') && s.focusedKey && s.editable) {
      e.preventDefault();
      if (narrow) pane = 'criteria';
      s.startOverride(s.focusedKey, k === 'm' ? 'met' : 'not_met');
      critPane?.focusReason();
    } else if (KEY_ACTION[k] && d.allowed_actions.includes(KEY_ACTION[k]) && !s.conflict) {
      e.preventDefault();
      s.dialog = KEY_ACTION[k];
    }
  }
</script>

<svelte:window {onkeydown} />

{#if s.loading && !d}
  <div class="flex min-h-0 flex-1 flex-col" aria-busy="true">
    <div class="flex h-16 shrink-0 items-center justify-between border-b border-line bg-surface px-6">
      <div class="flex w-1/2 flex-col gap-2"><Skeleton width="60%" height={14} /><Skeleton width="80%" /></div>
      <Skeleton width="120px" height={14} />
    </div>
    <div class="grid min-h-0 flex-1 grid-cols-[minmax(0,1.15fr)_minmax(440px,1fr)]">
      <div class="flex flex-col gap-3 p-8">
        {#each Array.from({ length: 12 }, (_, i) => i) as i (i)}<Skeleton width="{60 + ((i * 17) % 38)}%" />{/each}
      </div>
      <div class="flex flex-col gap-5 border-l border-line bg-surface p-4">
        {#each Array.from({ length: 6 }, (_, i) => i) as i (i)}<Skeleton width="{55 + ((i * 23) % 40)}%" height={12} />{/each}
      </div>
    </div>
  </div>
{:else if s.notFound}
  <div class="px-6 py-6">
    <h1 class="text-xl font-semibold">Case not found</h1>
    <EmptyState message="No case with this ID.">
      {#snippet action()}<a href="/" onclick={link} class="font-medium text-accent underline underline-offset-2">Back to worklist</a>{/snippet}
    </EmptyState>
  </div>
{:else if s.error || !d}
  <div class="px-6 py-6">
    <h1 class="mb-4 text-xl font-semibold">Case review</h1>
    <ErrorState message="This case didn't load." onretry={() => s.load()} />
  </div>
{:else}
  <div class="flex min-h-0 flex-1 flex-col">
    <header class="flex min-h-16 shrink-0 items-center gap-8 border-b border-line bg-surface px-6 py-2">
      <div class="min-w-0">
        <nav aria-label="Breadcrumb" class="text-xs text-ink-2">
          <a href="/" onclick={link} class="hover:text-ink hover:underline">Worklist</a> / <span class="num" aria-current="page">{d.member.member_id}</span>
        </nav>
        <h1 class="truncate text-lg font-semibold">
          <span class="num font-medium">{d.member.member_id}</span> · {d.member.age} {d.member.sex} · {d.service_name}
        </h1>
        <p class="text-ink-2">
          CPT <span class="num">{d.cpt_codes.join(', ')}</span>, ICD-10 <span class="num">{d.icd10_codes.join(', ')}</span>.
          <span class={d.urgency === 'expedited' ? 'font-semibold text-sla-soon' : ''}>{URGENCY[d.urgency]}</span>.
          Policy: {d.policy.name}, version {d.policy.version}{#if d.provider_name}. {d.provider_name}{/if}
        </p>
      </div>
      <div class="ml-auto shrink-0">
        <SlaClock sla={d.sla} asOf={d.as_of} loadedAt={s.loadedAt} size="lg" />
      </div>
    </header>

    {#if s.conflict}
      <div role="alert" class="flex shrink-0 items-center gap-3 border-b border-line bg-warn-soft px-6 py-2 text-sm text-ink" data-state="conflict">
        <p class="flex-1">Someone else changed this case. Reload to see their changes.</p>
        <Button size="sm" onclick={() => s.load()}>Reload case</Button>
      </div>
    {/if}

    {#if narrow}
      <div class="shrink-0 bg-bg px-6 pt-2">
        <Tabs
          label="Case panes"
          idPrefix="pane"
          tabs={[
            { value: 'documents', label: 'Documents' },
            { value: 'criteria', label: 'Criteria' },
          ]}
          bind:value={pane}
        />
      </div>
      <div class="flex min-h-0 flex-1 flex-col">
        {#if pane === 'documents'}<DocumentPane {s} bind:this={docPane} />{:else}<CriteriaPane {s} bind:this={critPane} />{/if}
      </div>
    {:else}
      <div class="grid min-h-0 flex-1 grid-cols-[minmax(0,1.15fr)_minmax(440px,1fr)]">
        <DocumentPane {s} bind:this={docPane} />
        <CriteriaPane {s} bind:this={critPane} />
      </div>
    {/if}

    <DecisionBar {s} />
  </div>
  <DecisionDialog {s} />
{/if}
