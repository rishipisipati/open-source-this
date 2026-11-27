<script lang="ts">
  import { theme, type ThemeMode } from '../stores/theme.svelte';
  const MODES: { m: ThemeMode; label: string }[] = [
    { m: 'system', label: 'System theme' },
    { m: 'light', label: 'Light theme' },
    { m: 'dark', label: 'Dark theme' },
  ];
</script>

<div class="flex items-center rounded-sm border border-line-strong p-0.5" role="group" aria-label="Theme">
  {#each MODES as { m, label } (m)}
    <button
      type="button"
      class="grid h-6 w-7 place-items-center rounded-[3px] text-ink-2 hover:text-ink {theme.mode === m ? 'bg-surface-2 text-ink' : ''}"
      aria-pressed={theme.mode === m}
      aria-label={label}
      title={label}
      onclick={() => theme.set(m)}
    >
      <svg width="14" height="14" viewBox="0 0 16 16" fill="none" aria-hidden="true">
        {#if m === 'system'}
          <rect x="2" y="3" width="12" height="8.5" rx="1.5" stroke="currentColor" stroke-width="1.4" /><path d="M6 14h4" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
        {:else if m === 'light'}
          <circle cx="8" cy="8" r="3" stroke="currentColor" stroke-width="1.4" /><path d="M8 1.5v1.5M8 13v1.5M1.5 8H3M13 8h1.5M3.4 3.4l1 1M11.6 11.6l1 1M3.4 12.6l1-1M11.6 4.4l1-1" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
        {:else}
          <path d="M13 9.5A5.5 5.5 0 0 1 6.5 3a5.5 5.5 0 1 0 6.5 6.5z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round" />
        {/if}
      </svg>
    </button>
  {/each}
</div>
