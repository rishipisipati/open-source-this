<script lang="ts">
  import Modal from '../components/Modal.svelte';
  import SkeletonRows from '../components/SkeletonRows.svelte';
  import ErrorState from '../components/ErrorState.svelte';
  import { api, unwrap, reason } from '../api/client';
  import type { Diff } from '../api/types';
  import { docLabel } from '../coding';
  import { decimal, int } from '../format';
  // Near-dup diff view. The server computes the word diff; this only renders ops. n/p jump between changes.
  let { docId, against, onclose }: { docId: number; against: number | null; onclose: () => void } = $props();
  let diff = $state<Diff | null>(null);
  let error = $state<string | null>(null);
  let body: HTMLDivElement | null = $state(null);
  let at = -1;
  async function load() {
    error = null;
    diff = null;
    try {
      diff = await unwrap(api.GET('/api/documents/{id}/diff', { params: { path: { id: docId }, query: against != null ? { against } : {} } }));
    } catch (e) {
      error = reason(e);
    }
  }
  $effect(() => {
    void docId;
    void against;
    void load();
  });
  const words = (s: string) => s.split(/\s+/).filter(Boolean).length;
  const added = $derived(diff ? diff.ops.filter((o) => o.op === 'ins').reduce((n, o) => n + words(o.text), 0) : 0);
  const removed = $derived(diff ? diff.ops.filter((o) => o.op === 'del').reduce((n, o) => n + words(o.text), 0) : 0);
  function jump(dir: 1 | -1) {
    const marks = body ? Array.from(body.querySelectorAll<HTMLElement>('[data-change]')) : [];
    if (!marks.length) return;
    at = (at + dir + marks.length) % marks.length;
    marks[at]?.scrollIntoView({ block: 'center' });
    marks[at]?.focus();
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'n') jump(1);
    else if (e.key === 'p') jump(-1);
  }
</script>

<Modal open title="Differences from near-duplicate" width={960} {onclose}>
  <div {onkeydown} role="presentation">
    {#if error}
      <ErrorState message={error} onretry={load} />
    {:else if !diff}
      <div aria-busy="true"><SkeletonRows rows={6} cols={1} /></div>
    {:else}
      <div class="mb-3 flex flex-wrap items-baseline gap-x-6 gap-y-1 border-b border-line pb-2 font-mono text-xs">
        <span>This: {docLabel(diff.doc_id)}</span>
        <span>Compared with: {docLabel(diff.against_id)}</span>
        <span>Jaccard {decimal(diff.jaccard, 2)}</span>
      </div>
      <p class="mb-3 text-sm text-ink-2" aria-live="polite">
        {int(added)} words added, {int(removed)} removed, Jaccard {decimal(diff.jaccard, 2)}, {int(diff.shingles_shared)} of {int(diff.shingles_total)} shingles shared. Press n / p for next / previous change.
      </p>
      <div bind:this={body} class="w-read max-h-[55vh] overflow-auto whitespace-pre-wrap pr-2">
        {#each diff.ops as o, i (i)}{#if o.op === 'eq'}{o.text}{:else if o.op === 'ins'}<ins class="w-ins" data-change tabindex="-1"><span class="sr-only">added: </span><span aria-hidden="true" class="font-mono text-xs text-ink-3">+</span>{o.text}</ins>{:else}<del class="w-del" data-change tabindex="-1"><span class="sr-only">removed: </span><span aria-hidden="true" class="font-mono text-xs">−</span>{o.text}</del>{/if}{/each}
      </div>
    {/if}
  </div>
</Modal>
