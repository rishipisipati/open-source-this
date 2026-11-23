<script lang="ts">
  import type { Role } from '../../api/types';
  import { roleName, roleRank } from '../../format';

  let { role }: { role: Role } = $props();
  const rank = $derived(roleRank(role));
</script>

<span class="inline-flex h-5 shrink-0 items-center gap-1.5 rounded-sm border border-line bg-sunken px-1.5 font-mono text-2xs text-ink">
  <span class="flex gap-px" aria-hidden="true">
    {#each [1, 2, 3, 4] as i (i)}
      <span class="h-2 w-0.75 rounded-xs {i <= rank ? 'bg-accent' : 'bg-line-strong'}"></span>
    {/each}
  </span>
  {roleName(role)}
</span>
