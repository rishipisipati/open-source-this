<script lang="ts">
  import GlobalSearch from './GlobalSearch.svelte';
  import ViewAsChip from './ViewAsChip.svelte';
  import UserMenu from './UserMenu.svelte';
  import { session } from '../../session.svelte';

  let { title, searchInput = $bindable(null) }: { title: string; searchInput?: HTMLInputElement | null } = $props();
</script>

<header class="relative z-20 flex h-topbar shrink-0 items-center gap-4 border-b border-line bg-surface px-4">
  <h1 class="w-44 shrink-0 font-display text-xl font-semibold tracking-tight text-ink">{title}</h1>
  <div class="flex flex-1 justify-start"><GlobalSearch bind:input={searchInput} /></div>
  <div class="flex items-center gap-3">
    <ViewAsChip />
    <UserMenu />
  </div>
  {#if session.readOnly}<span class="absolute inset-x-0 -bottom-px h-0.5 bg-warn" aria-hidden="true"></span>{/if}
</header>
