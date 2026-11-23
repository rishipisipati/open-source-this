<script lang="ts">
  import type { ReachTile } from '../../api/types';
  import { num } from '../../format';

  let { tiles, onselect }: { tiles: ReachTile[]; onselect: (t: ReachTile) => void } = $props();
</script>

<div class="flex flex-col gap-3">
  <h2 class="text-2xs font-semibold tracking-wider text-muted uppercase">{tiles.length} smaller folders</h2>
  <ul class="flex flex-col">
    {#each tiles as t (`${t.kind}:${t.folder_id}`)}
      <li class="border-b border-line">
        <button class="flex h-9 w-full items-center gap-2 rounded-sm px-1 text-left text-sm hover:bg-sunken" onclick={() => onselect(t)}>
          <span class="min-w-0 flex-1 truncate">{t.kind === 'files_here' ? `Files in ${t.name}` : t.name}</span>
          <span class="font-mono text-xs text-muted tabular">{num(t.file_count)}</span>
          <span class="w-10 text-right font-mono text-xs tabular">{t.reach_pct}%</span>
        </button>
      </li>
    {/each}
  </ul>
</div>
