<script lang="ts">
  import { session } from '../state/session.svelte';
  import { theme, type ThemePref } from '../state/theme.svelte';
  import { ui } from '../state/ui.svelte';
  import Avatar from './Avatar.svelte';
  import Icon from './Icon.svelte';

  let { compact = false, up = true }: { compact?: boolean; up?: boolean } = $props();
  let open = $state(false);
  let root: HTMLDivElement;
  const id = `um-${Math.random().toString(36).slice(2, 7)}`;
  const opts: { v: ThemePref; label: string; icon: string }[] = [
    { v: 'system', label: 'System', icon: 'monitor' },
    { v: 'light', label: 'Light', icon: 'sun' },
    { v: 'dark', label: 'Dark', icon: 'moon' },
  ];
  function outside(e: MouseEvent) {
    if (open && !root.contains(e.target as Node)) open = false;
  }
  function key(e: KeyboardEvent) {
    if (e.key === 'Escape' && open) {
      e.stopPropagation();
      open = false;
      root.querySelector<HTMLButtonElement>('button')?.focus();
    }
  }
  const name = $derived(session.me?.user.display_name ?? session.me?.user.email ?? '');
</script>

<svelte:window onclick={outside} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="relative" bind:this={root} onkeydown={key}>
  <button
    class="flex w-full items-center gap-2.5 rounded-[7px] p-1.5 text-left hover:bg-surface-2"
    aria-expanded={open}
    aria-controls={id}
    aria-label={compact ? 'Account and theme' : undefined}
    onclick={() => (open = !open)}
  >
    <Avatar {name} size={compact ? 28 : 26} />
    {#if !compact}
      <span class="min-w-0 text-xs leading-4">
        <span class="block truncate text-text">{session.me?.user.email}</span>
        <span class="block text-muted">press ? for shortcuts</span>
      </span>
    {/if}
  </button>
  {#if open}
    <div
      {id}
      class="absolute z-50 w-56 rounded-[9px] border border-border bg-surface p-1.5 shadow-2 {up
        ? 'bottom-full mb-2 left-0'
        : 'top-full mt-2 right-0'}"
    >
      <div class="truncate px-2 py-1.5 text-xs text-muted">{session.me?.user.email}</div>
      <div class="caps px-2 pt-2 pb-1">Theme</div>
      <div role="radiogroup" aria-label="Theme" class="grid grid-cols-3 gap-1 px-1">
        {#each opts as o (o.v)}
          <button
            role="radio"
            aria-checked={theme.pref === o.v}
            class="flex flex-col items-center gap-1 rounded-[6px] py-1.5 text-[11px] {theme.pref === o.v
              ? 'bg-surface-3 text-text'
              : 'text-muted hover:bg-surface-2'}"
            onclick={() => theme.set(o.v)}
          >
            <Icon name={o.icon} />{o.label}
          </button>
        {/each}
      </div>
      <div class="my-1.5 border-t border-border"></div>
      <button
        class="flex w-full items-center gap-2 rounded-[6px] px-2 py-1.5 text-sm hover:bg-surface-2"
        onclick={() => {
          open = false;
          ui.shortcuts = true;
        }}
      >
        <Icon name="keyboard" />Keyboard shortcuts
      </button>
      <button
        class="flex w-full items-center gap-2 rounded-[6px] px-2 py-1.5 text-sm hover:bg-surface-2"
        onclick={() => session.signOut()}
      >
        <Icon name="logout" />Sign out
      </button>
    </div>
  {/if}
</div>
