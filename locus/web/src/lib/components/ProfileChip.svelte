<script lang="ts">
  import type { AssessmentProfile } from '../api/types';
  import { MODE_LABEL, disabledLabels, profileSummary } from '../graph/profile';

  // "Assessment profile: Explore · Regressions off" chip with a small explanatory popover
  // (disclosure pattern). Renders nothing for the plain default (view, nothing disabled).
  let { profile }: { profile: AssessmentProfile | null | undefined } = $props();

  const uid = $props.id();
  const summary = $derived(profileSummary(profile));
  const off = $derived(profile ? disabledLabels(profile) : []);
  let open = $state(false);
  let root: HTMLDivElement | null = $state(null);
  let trigger: HTMLButtonElement | null = $state(null);

  $effect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => {
      if (root && !root.contains(e.target as Node)) open = false;
    };
    document.addEventListener('pointerdown', away);
    return () => document.removeEventListener('pointerdown', away);
  });
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && open) {
      e.stopPropagation();
      open = false;
      trigger?.focus();
    }
  }
</script>

{#if summary && profile}
  <!-- svelte-ignore a11y_no_static_element_interactions (Escape handler for the disclosure) -->
  <div class="relative" bind:this={root} {onkeydown}>
    <button
      bind:this={trigger}
      type="button"
      class="pchip inline-flex h-[26px] max-w-full items-center gap-1.5 rounded-full border border-line bg-surface px-2.5 text-xs text-ink-2 shadow-[var(--shadow-1)] hover:text-ink"
      aria-expanded={open}
      aria-controls="profile-pop-{uid}"
      data-testid="profile-chip"
      onclick={() => (open = !open)}
    >
      <svg class="shrink-0" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M6 1.2 10.2 3v3c0 2.4-1.8 4.2-4.2 4.8C3.6 10.2 1.8 8.4 1.8 6V3z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" /></svg>
      <span class="truncate"><span class="font-semibold">Assessment profile:</span> {summary}</span>
    </button>
    {#if open}
      <div
        id="profile-pop-{uid}"
        role="region"
        aria-label="Assessment profile details"
        class="absolute left-1/2 top-full z-20 mt-1.5 w-[300px] max-w-[calc(100vw-24px)] -translate-x-1/2 rounded-[10px] border border-line bg-surface p-3 text-xs text-ink-2 shadow-[var(--shadow-2)]"
      >
        <p class="text-ink"><span class="font-semibold">{MODE_LABEL[profile.mode]}.</span>
          {profile.mode === 'explore' ? 'You can add rows of your own. They stay in this tab and are never saved.' : 'You can pan, zoom and play sliders. Nothing you do is saved.'}</p>
        {#if off.length}
          <p class="mt-2">Turned off by the author for this link: {off.join(', ')}.</p>
          <p class="mt-1 text-ink-3">The engine enforces this on every calculation, not just in this view.</p>
        {/if}
      </div>
    {/if}
  </div>
{/if}
