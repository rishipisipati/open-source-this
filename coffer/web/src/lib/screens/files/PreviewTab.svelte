<script lang="ts">
  import { api, unwrap } from '../../api/client';
  import type { ItemDetail, Preview } from '../../api/types';
  import { Resource } from '../../resource.svelte';
  import ErrorState from '../../components/ui/ErrorState.svelte';
  import EmptyState from '../../components/ui/EmptyState.svelte';
  import Button from '../../components/ui/Button.svelte';
  import { parseCsv } from './csv';
  import { bytes, num, plural } from '../../format';

  let { item, ondownload, onopenfolder }: { item: ItemDetail; ondownload: () => void; onopenfolder: () => void } = $props();
  const res = new Resource<Preview>();
  const load = () => res.load((signal) => unwrap(api.GET('/items/{item_id}/preview', { params: { path: { item_id: item.id } }, signal })));
  $effect(() => {
    if (item.kind === 'file') void load();
  });

  const csv = $derived(res.data?.kind === 'csv' && res.data.text ? parseCsv(res.data.text) : null);
  const json = $derived.by(() => {
    if (res.data?.kind !== 'json' || !res.data.text) return null;
    try {
      return JSON.stringify(JSON.parse(res.data.text), null, 2);
    } catch {
      return res.data.text;
    }
  });
</script>

<div class="p-4">
  {#if item.kind === 'folder'}
    <dl class="grid grid-cols-[8rem_1fr] gap-y-2 text-sm">
      <dt class="text-muted">Files</dt><dd class="font-mono tabular">{num(item.file_count ?? 0)}</dd>
      <dt class="text-muted">Principals</dt><dd class="font-mono tabular">{num(item.access_count)}</dd>
      <dt class="text-muted">Your role</dt><dd>{item.my_role ?? 'None'}</dd>
    </dl>
    <Button class="mt-4" icon="folder" onclick={onopenfolder}>Open folder</Button>
  {:else if res.status === 'loading' || res.status === 'idle'}
    <div aria-hidden="true" class="flex flex-col gap-2">
      {#each [90, 70, 82, 40, 76, 64, 88, 30] as w, i (i)}<span class="skeleton h-3 rounded-sm" style="width:{w}%"></span>{/each}
    </div>
  {:else if res.status === 'error'}
    <ErrorState title="Couldn't load the preview" error={res.error} onretry={load} />
  {:else if res.data}
    {@const p = res.data}
    {#if p.kind === 'none' || p.text === null}
      <EmptyState icon="file" title="No preview" body="No preview for this file type. Download to open.">
        {#snippet action()}<Button variant="primary" icon="download" onclick={ondownload}>Download</Button>{/snippet}
      </EmptyState>
    {:else if csv}
      <div class="overflow-x-auto rounded-md border border-line">
        <table class="w-full border-collapse font-mono text-xs">
          <caption class="sr-only">Preview of {item.name}</caption>
          {#if csv[0]}
            <thead><tr class="bg-sunken">{#each csv[0] as h, i (i)}<th scope="col" class="border-b border-line px-2 py-1 text-left font-semibold whitespace-nowrap">{h}</th>{/each}</tr></thead>
          {/if}
          <tbody>
            {#each csv.slice(1) as r, ri (ri)}
              <tr class="border-b border-line last:border-0">{#each r as c, ci (ci)}<td class="px-2 py-1 whitespace-nowrap">{c}</td>{/each}</tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else}
      <pre class="font-mono text-xs leading-5 whitespace-pre-wrap text-ink {p.kind === 'markdown' ? 'font-sans text-sm leading-6' : ''}">{json ?? p.text}</pre>
    {/if}
    {#if p.truncated}<p class="mt-3 text-xs text-muted">Showing the first 256 KB of {bytes(item.size_bytes)}. Download to see the rest.</p>{/if}
    {#if csv && csv.length >= 200}<p class="mt-2 text-xs text-muted">Showing the first {plural(199, 'row')}.</p>{/if}
  {/if}
</div>
