<script lang="ts">
  import { api, unwrap } from '../../api/client';
  import type { ReceiptDetail } from '../../api/types';
  import { Resource } from '../../resource.svelte';
  import { router } from '../../router.svelte';
  import { dateTime, num } from '../../format';
  import Drawer from '../../components/ui/Drawer.svelte';
  import LabelPill from '../../components/ui/LabelPill.svelte';
  import ErrorState from '../../components/ui/ErrorState.svelte';
  import Icon from '../../components/ui/Icon.svelte';

  let { receiptId, onclose }: { receiptId: string; onclose: () => void } = $props();
  const res = new Resource<ReceiptDetail>();
  const load = () => res.load((signal) => unwrap(api.GET('/receipts/{receipt_id}', { params: { path: { receipt_id: receiptId } }, signal })));
  $effect(() => {
    void receiptId;
    void load();
  });
  const r = $derived(res.data);
  const reasons = $derived(
    r
      ? [
          { k: 'label_blocks_agents', t: 'Label blocks agents', n: r.withheld.label_blocks_agents },
          { k: 'outside_agent_scope', t: 'Outside agent scope', n: r.withheld.outside_agent_scope },
          { k: 'owner_lacks_access', t: 'Owner lacks access', n: r.withheld.owner_lacks_access },
        ]
      : [],
  );
</script>

<Drawer title={r ? `Receipt #${r.display_id}` : 'Receipt'} subtitle={r ? `“${r.query}”` : ''} {onclose}>
  {#if res.status === 'error'}
    <ErrorState title="Couldn't load the receipt" error={res.error} onretry={load} />
  {:else if !r}
    <div class="flex flex-col gap-3 p-4" aria-hidden="true">{#each [70, 50, 80, 60] as w, i (i)}<span class="skeleton h-3 rounded-sm" style="width:{w}%"></span>{/each}</div>
  {:else}
    <div class="flex flex-col gap-5 p-4">
      <dl class="grid grid-cols-[7rem_1fr] gap-y-1.5 text-sm">
        <dt class="text-muted">Agent</dt><dd class="text-ink">{r.agent.name}</dd>
        <dt class="text-muted">When</dt><dd>{dateTime(r.created_at)}</dd>
        <dt class="text-muted">Via</dt><dd>{r.via === 'api' ? 'Token API' : `Console${r.invoked_by ? `, run by ${r.invoked_by.name}` : ''}`}</dd>
        <dt class="text-muted">Policy version</dt><dd class="font-mono">{r.policy_version}</dd>
        <dt class="text-muted">Receipt id</dt><dd class="truncate font-mono text-xs" title={r.id}>{r.id}</dd>
      </dl>
      <section aria-labelledby="rc-returned">
        <h3 id="rc-returned" class="mb-2 text-xs font-semibold text-muted">Returned · <span class="font-mono">{num(r.returned)}</span></h3>
        {#if r.returned_items.length === 0}
          <p class="text-sm text-muted">No files were returned.</p>
        {:else}
          <ul class="flex flex-col">
            {#each r.returned_items as it (it.id)}
              <li class="flex h-8 items-center gap-2 border-b border-line">
                <Icon name="file" size={14} class="text-muted" />
                <a class="min-w-0 flex-1 truncate font-mono text-xs text-ink hover:underline" href={router.href('/files', { open: it.id })} title={it.id}>{it.path}</a>
                {#if it.label}<LabelPill label={it.label} />{/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>
      <section aria-labelledby="rc-withheld" id="receipt-withheld">
        <h3 id="rc-withheld" class="mb-2 text-xs font-semibold text-muted">Withheld · <span class="font-mono">{num(r.withheld.total)}</span></h3>
        <ul class="flex flex-col">
          {#each reasons as x (x.k)}
            <li class="flex h-8 items-center justify-between border-b border-line text-sm">
              <span class="flex items-center gap-2">{#if x.k === 'label_blocks_agents' && x.n}<span class="hatch-blocked h-3 w-3 rounded-xs" aria-hidden="true"></span>{/if}{x.t}</span>
              <span class="font-mono tabular">{num(x.n)}</span>
            </li>
          {/each}
        </ul>
        <p class="mt-2 text-xs text-muted">Withheld files are counted, never identified.</p>
      </section>
    </div>
  {/if}
</Drawer>
