<script lang="ts">
  import { api, toApiError, unwrap, type ResultItemDetail } from '../../lib/api/client';
  import { explain } from '../../lib/explain.svelte';
  import { f2, int, pct, statusLabel } from '../../lib/format';
  import { toast } from '../../lib/toast.svelte';
  import { announce, isTyping } from '../../lib/ui.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Drawer from '../../lib/components/Drawer.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import ItemStatus from '../../lib/components/ItemStatus.svelte';
  import Skeleton from '../../lib/components/Skeleton.svelte';
  import StatTile from '../../lib/components/StatTile.svelte';
  import StatusChip from '../../lib/components/StatusChip.svelte';
  import Textarea from '../../lib/components/Textarea.svelte';
  import { FLAGS } from './flags';

  interface Props {
    open: boolean;
    formId: number;
    formName: string;
    itemId: number | null;
    sittingId: number | null;
    onsent: () => void;
  }
  let { open = $bindable(), formId, formName, itemId, sittingId, onsent }: Props = $props();
  let d = $state<ResultItemDetail | null>(null);
  let st = $state<'loading' | 'error' | 'ready'>('loading');
  let reviewOpen = $state(false);
  let comment = $state('');
  let commentErr = $state<string | null>(null);
  let sending = $state(false);

  async function load() {
    if (itemId === null) return;
    st = 'loading';
    reviewOpen = false;
    try {
      d = await unwrap(
        api.GET('/api/forms/{formId}/results/items/{itemId}', { params: { path: { formId, itemId }, query: { sitting_id: sittingId ?? undefined } } }),
      );
      st = 'ready';
    } catch {
      st = 'error';
    }
  }
  $effect(() => {
    if (open && itemId !== null) void load();
  });

  export function startReview() {
    if (!d || d.status !== 'approved') return;
    comment = `Flagged in ${formName} results${d.flags.length ? ': ' + d.flags.map((f) => f.label).join(', ') : ''}.`;
    reviewOpen = true;
  }

  async function send() {
    if (!d) return;
    if (!comment.trim()) {
      commentErr = 'A comment is required for every status change.';
      return;
    }
    commentErr = null;
    sending = true;
    try {
      const item = await unwrap(api.GET('/api/items/{itemId}', { params: { path: { itemId: d.item_id } } }));
      const r = await unwrap(
        api.POST('/api/items/{itemId}/transitions', { params: { path: { itemId: d.item_id } }, body: { to: 'in_review', comment: comment.trim(), version: item.version } }),
      );
      const msg = `Item ${r.code} sent to review. Its status is now ${statusLabel(r.status).toLowerCase()}.`;
      toast.success(msg);
      announce(msg);
      d = { ...d, status: r.status };
      reviewOpen = false;
      onsent();
    } catch (e) {
      const err = toApiError(e);
      toast.error(err.code === 'invalid-transition' ? 'Only approved items can be sent to review.' : `Could not send to review. ${err.message}`);
    } finally {
      sending = false;
    }
  }
  function onkeydown(e: KeyboardEvent) {
    if (!open || explain.open || e.defaultPrevented || isTyping(e)) return;
    if (e.key === 's' && !e.metaKey && !e.ctrlKey && !e.altKey) {
      e.preventDefault();
      startReview();
    }
  }
</script>

<svelte:window {onkeydown} />

<Drawer {open} title={d ? `${d.code} · position ${d.position}` : 'Item detail'} width={640} onclose={() => (open = false)} testid="result-item">
  {#snippet subtitle()}{#if d}<span class="flex items-center gap-2"><ItemStatus status={d.status} /> {int(d.n)} responses · upper and lower groups {d.upper_n} / {d.lower_n}</span>{/if}{/snippet}
  <div class="flex flex-col gap-5">
    {#if st === 'loading'}
      <div class="flex flex-col gap-3" aria-busy="true"><Skeleton h={50} /><div class="grid grid-cols-2 gap-3"><Skeleton h={70} /><Skeleton h={70} /></div><Skeleton h={140} /></div>
    {:else if st === 'error'}
      <div role="alert" class="flex items-center gap-3 rounded-md border border-danger bg-danger-soft p-3 text-sm text-danger-fg">
        <span class="flex-1">Could not load the item analysis. The analysis service returned an error.</span><Button size="sm" onclick={load}>Retry</Button>
      </div>
    {:else if d}
      <p class="text-base text-fg">{d.stem}</p>
      <div class="grid grid-cols-2 gap-3">
        <StatTile label="p-value" stat={d.p} size="md" />
        <StatTile label="Point-biserial" stat={d.r_pb} size="md" />
      </div>
      {#if d.flags.length}
        <div class="flex flex-wrap items-center gap-2">
          <span class="caps">Flags</span>
          {#each d.flags as f (f.code)}
            <StatusChip tone={FLAGS[f.code]?.tone ?? 'warning'} icon="flag" label="{f.label}: {FLAGS[f.code]?.rule ?? ''}. Explain" onclick={() => explain.show(f.trace)}>{f.label}</StatusChip>
          {/each}
        </div>
      {/if}
      <section aria-labelledby="dist-h">
        <h3 id="dist-h" class="caps mb-2">Distractor analysis</h3>
        <table class="w-full text-sm">
          <thead>
            <tr class="border-b border-border text-left text-2xs font-semibold tracking-[var(--tracking-caps)] text-fg-muted uppercase">
              <th scope="col" class="py-1.5 pr-2">Option</th>
              <th scope="col" class="py-1.5 pr-2 text-right">Chose</th>
              <th scope="col" class="py-1.5 pr-2 text-right">Upper 27%</th>
              <th scope="col" class="py-1.5 pr-2 text-right">Lower 27%</th>
              <th scope="col" class="py-1.5 pr-2 text-right">r_pb</th>
              <th scope="col" class="py-1.5">Flags</th>
            </tr>
          </thead>
          <tbody>
            {#each d.distractors as o (o.label)}
              <tr class="border-b border-border align-top {o.is_key ? 'bg-success-soft' : ''}">
                <td class="py-2 pr-2">
                  <span class="flex items-start gap-2">
                    <span class="num font-semibold {o.is_key ? 'text-success-fg' : 'text-fg'}">{o.label}</span>
                    <span class="text-fg">{o.text}{#if o.is_key}<span class="ml-1.5 inline-flex items-center gap-0.5 text-2xs font-semibold text-success-fg"><Icon name="check" size={12} />key</span>{/if}</span>
                  </span>
                </td>
                <td class="num py-2 pr-2 text-right">{pct(o.share)}</td>
                <td class="num py-2 pr-2 text-right">{pct(o.share_upper)}</td>
                <td class="num py-2 pr-2 text-right">{pct(o.share_lower)}</td>
                <td class="num py-2 pr-2 text-right {!o.is_key && (o.r_pb ?? 0) > 0 ? 'font-semibold text-danger-fg' : ''}">{f2(o.r_pb)}</td>
                <td class="py-2">{#each o.flags as fl (fl)}<StatusChip tone={FLAGS[fl]?.tone ?? 'warning'} icon="flag" label="{FLAGS[fl]?.label}: {FLAGS[fl]?.rule}">{FLAGS[fl]?.label ?? fl}</StatusChip>{/each}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </section>
      {#if reviewOpen}
        <section class="flex flex-col gap-3 rounded-md border border-border bg-bg p-3" aria-label="Send to review">
          <Textarea label="Comment for reviewers" bind:value={comment} error={commentErr} aria-required="true" data-autofocus />
          <div class="flex justify-end gap-2">
            <Button variant="ghost" onclick={() => (reviewOpen = false)}>Cancel</Button>
            <Button variant="primary" loading={sending} onclick={send}>Send to review</Button>
          </div>
        </section>
      {/if}
    {/if}
  </div>
  {#snippet footer()}
    <span class="flex-1 text-xs text-fg-muted">{d && d.status !== 'approved' ? `Status is ${statusLabel(d.status).toLowerCase()}; only approved items go back to review.` : 'Published snapshot; later edits never change it.'}</span>
    <Button kbd="s" icon="flag" disabled={!d || d.status !== 'approved' || reviewOpen} onclick={startReview} aria-keyshortcuts="s">Send to review</Button>
  {/snippet}
</Drawer>
