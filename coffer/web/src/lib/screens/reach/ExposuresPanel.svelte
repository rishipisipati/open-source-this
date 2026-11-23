<script lang="ts">
  import type { Exposure } from '../../api/types';
  import { num, plural } from '../../format';
  import LabelPill from '../../components/ui/LabelPill.svelte';

  let { exposures, count, subjectName, onopen }: { exposures: Exposure[]; count: number; subjectName: string; onopen: (id: string) => void } = $props();
  const via: Record<Exposure['path_kind'], string> = { guest: 'via a guest', link: 'via a share link', agent: 'via an agent' };
</script>

<div class="flex flex-col gap-3">
  <h2 class="text-2xs font-semibold tracking-wider text-muted uppercase">Exposures</h2>
  <p class="text-sm text-muted">
    {#if count === 0}
      {subjectName} reaches no Confidential or Restricted items through a guest, link or agent path.
    {:else}
      {plural(count, 'item')} where {subjectName} reaches Confidential or Restricted files through a guest, link or agent path.
    {/if}
  </p>
  <ul class="flex flex-col">
    {#each exposures as x (x.item.id)}
      <li class="border-b border-line">
        <button class="flex w-full flex-col gap-1 rounded-sm px-1 py-2 text-left hover:bg-sunken" onclick={() => onopen(x.item.id)}>
          <span class="flex w-full items-center gap-2">
            <span class="min-w-0 flex-1 truncate font-mono text-xs text-ink" title={x.item.path}>{x.item.path}</span>
            <LabelPill label={x.label} />
          </span>
          <span class="text-xs text-muted"><span class="font-mono tabular">{num(x.file_count)}</span> files {via[x.path_kind]}. {x.detail}</span>
        </button>
      </li>
    {/each}
  </ul>
  {#if count > exposures.length}<p class="text-xs text-muted">Showing {exposures.length} of {num(count)}.</p>{/if}
</div>
