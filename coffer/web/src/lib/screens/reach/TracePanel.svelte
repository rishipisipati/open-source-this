<script lang="ts">
  import { api, unwrap } from '../../api/client';
  import type { PrincipalRef, ReachTile, Trace } from '../../api/types';
  import { Resource } from '../../resource.svelte';
  import { num } from '../../format';
  import TraceList from '../../components/ui/TraceList.svelte';
  import LabelPill from '../../components/ui/LabelPill.svelte';
  import RoleBadge from '../../components/ui/RoleBadge.svelte';
  import Button from '../../components/ui/Button.svelte';
  import ErrorState from '../../components/ui/ErrorState.svelte';

  let {
    subject,
    tile,
    canGrant,
    ongrant,
    onopen,
  }: { subject: PrincipalRef; tile: ReachTile; canGrant: boolean; ongrant: () => void; onopen: (id: string) => void } = $props();

  let showFiles = $state(false);
  const res = new Resource<Trace>();
  const load = () =>
    res.load((signal) =>
      unwrap(api.GET('/reach/trace', { params: { query: { principal_id: subject.id, item_id: tile.folder_id, files: showFiles ? 20 : 0 } }, signal })),
    );
  $effect(() => {
    void subject.id;
    void tile.folder_id;
    void showFiles;
    void load();
  });
  const tr = $derived(res.data);
</script>

<div class="flex flex-col gap-3">
  <h2 class="text-2xs font-semibold tracking-wider text-muted uppercase">Trace</h2>
  <div>
    <div class="flex items-center gap-2">
      <h3 class="truncate font-display text-lg font-semibold text-ink">{tile.kind === 'files_here' ? `Files in ${tile.name}` : tile.name}</h3>
      {#if tile.label}<LabelPill label={tile.label} />{/if}
    </div>
    <p class="truncate font-mono text-xs text-muted">{tile.path}</p>
  </div>
  {#if res.status === 'error'}
    <ErrorState title="Couldn't load the trace" error={res.error} onretry={load} />
  {:else if !tr || res.status === 'loading'}
    <div class="flex flex-col gap-3" aria-hidden="true">
      <span class="skeleton h-4 w-56 rounded-sm"></span>
      {#each [1, 2, 3] as i (i)}<div class="flex gap-3"><span class="skeleton size-5 rounded-pill"></span><span class="skeleton h-8 flex-1 rounded-sm"></span></div>{/each}
    </div>
  {:else}
    <p class="text-sm text-ink">
      <strong>{subject.name}</strong> reaches
      <span class="font-mono tabular">{num(tr.counts?.reached_files ?? tile.reached_files)}</span> of
      <span class="font-mono tabular">{num(tr.counts?.total_files ?? tile.file_count)}</span> files
    </p>
    <TraceList steps={tr.steps} />
    <div class="flex flex-wrap gap-2">
      <Button size="sm" variant="ghost" aria-expanded={showFiles} icon={showFiles ? 'chevron-down' : 'chevron-right'} onclick={() => (showFiles = !showFiles)}>Show files</Button>
      {#if canGrant}<Button size="sm" icon="plus" onclick={ongrant} kbd="g ↵">Grant…</Button>{/if}
      <Button size="sm" variant="ghost" icon="folder" onclick={() => onopen(tile.folder_id)}>Open in Files</Button>
    </div>
    {#if showFiles}
      {#if tr.files.length === 0}
        <p class="text-sm text-muted">No files directly in this folder.</p>
      {:else}
        <ul class="flex flex-col">
          {#each tr.files as f (f.id)}
            <li class="relative flex h-8 items-center gap-2 border-b border-line text-sm {f.blocked ? 'pl-2.5' : ''}">
              {#if f.blocked}<span class="hatch-blocked absolute inset-y-1 left-0 w-1 rounded-xs" aria-hidden="true"></span>{/if}
              <span class="min-w-0 flex-1 truncate font-mono text-xs" title={f.name}>{f.name}</span>
              {#if f.role && f.reached}<RoleBadge role={f.role} />
              {:else if f.blocked}<span class="text-xs text-blocked" title={f.blocked.detail}>Blocked</span>
              {:else}<span class="text-xs text-muted">No access</span>{/if}
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  {/if}
</div>
