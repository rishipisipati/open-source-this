<script lang="ts">
  import type { Role } from '../../api/types';
  import { ROLES, roleName, roleRank } from '../../format';

  let {
    value = $bindable('viewer'),
    label = 'Role',
    hideLabel = true,
    id = `role-${Math.random().toString(36).slice(2, 8)}`,
    onchange,
  }: { value?: Role; label?: string; hideLabel?: boolean; id?: string; onchange?: (r: Role) => void } = $props();

  function step(d: number) {
    const i = Math.min(ROLES.length - 1, Math.max(0, ROLES.indexOf(value) + d));
    const next = ROLES[i]!;
    if (next !== value) {
      value = next;
      onchange?.(next);
    }
  }
  const rank = $derived(roleRank(value));
</script>

<span class="inline-flex items-center gap-1.5">
  <label for={id} class={hideLabel ? 'sr-only' : 'text-xs font-semibold text-muted'}>{label}</label>
  <span class="relative inline-flex h-7 items-center rounded-sm border border-line-strong bg-sunken pl-2 align-middle">
    <span class="pointer-events-none flex gap-px" aria-hidden="true">
      {#each [1, 2, 3, 4] as i (i)}
        <span class="h-2.5 w-1 rounded-xs {i <= rank ? 'bg-accent' : 'bg-line-strong'}"></span>
      {/each}
    </span>
    <select
      {id}
      class="h-full appearance-none bg-transparent pr-6 pl-1.5 font-mono text-sm text-ink"
      bind:value
      onchange={() => onchange?.(value)}
      onkeydown={(e) => {
        if (e.key === 'ArrowLeft') {
          e.preventDefault();
          step(-1);
        } else if (e.key === 'ArrowRight') {
          e.preventDefault();
          step(1);
        }
      }}
    >
      {#each ROLES as r (r)}<option value={r}>{roleName(r)}</option>{/each}
    </select>
    <svg class="pointer-events-none absolute right-1.5 text-muted" width="12" height="12" viewBox="0 0 24 24" aria-hidden="true"
      ><path d="M6 9.5l6 6 6-6" fill="none" stroke="currentColor" stroke-width="2" /></svg
    >
  </span>
</span>
