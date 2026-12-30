<script lang="ts">
  import type { CaseState } from './state.svelte';
  import type { DecisionAction } from '../../lib/api/types';
  import { ACTION, ACTION_PAST, CRITERION } from '../../lib/labels';
  import { dateTime } from '../../lib/format';
  import RecommendationText from '../../lib/components/RecommendationText.svelte';
  import Glyph from '../../lib/components/Glyph.svelte';
  import Button from '../../lib/components/Button.svelte';
  import Kbd from '../../lib/components/Kbd.svelte';

  let { s }: { s: CaseState } = $props();

  // Fixed order: secondary actions first, the one primary action last.
  const ORDER: { action: DecisionAction; key: string; variant: 'secondary' | 'danger' | 'primary' }[] = [
    { action: 'request_info', key: 'i', variant: 'secondary' },
    { action: 'route_to_physician', key: 'r', variant: 'secondary' },
    { action: 'deny', key: 'd', variant: 'danger' },
    { action: 'approve', key: 'a', variant: 'primary' },
  ];
  const actions = $derived(ORDER.filter((o) => s.detail?.allowed_actions.includes(o.action)));
  const final = $derived.by(() => {
    const ds = s.detail?.decisions ?? [];
    const st = s.detail?.status;
    if (st !== 'approved' && st !== 'denied') return null;
    return [...ds].reverse().find((d) => d.action === 'approve' || d.action === 'deny') ?? null;
  });
  const counts = $derived(s.shown?.counts);
</script>

<footer class="flex h-16 shrink-0 items-center gap-4 border-t border-line-strong bg-surface px-6">
  <div class="flex min-w-0 items-center gap-4 xl:gap-6" aria-live="polite" aria-busy={s.previewing || s.saving ? 'true' : undefined} data-testid="recommendation">
    {#if s.shown}
      <RecommendationText value={s.shown.recommendation} size="lg" />
      {#if counts}
        <span class="flex items-center gap-4 whitespace-nowrap text-sm font-medium">
          <span class="u-tone-ok inline-flex items-center gap-1.5"><Glyph name={CRITERION.met.glyph} />{counts.met} met</span>
          <span class="u-tone-danger inline-flex items-center gap-1.5"><Glyph name={CRITERION.not_met.glyph} />{counts.not_met} not met</span>
          <span class="u-tone-warn inline-flex items-center gap-1.5"><Glyph name={CRITERION.not_found.glyph} />{counts.not_found} not found</span>
        </span>
      {/if}
      {#if s.preview}<span class="rounded-sm bg-accent-soft px-2 py-0.5 text-xs font-medium text-accent-ink">Preview, not saved</span>{/if}
    {/if}
  </div>
  <div class="ml-auto flex items-center gap-2">
    {#if final}
      <p class="text-sm text-ink-2">{ACTION_PAST[final.action]} by {final.by.name}, {dateTime(final.at)}</p>
    {:else if s.conflict}
      <p class="text-sm text-ink-2">Reload the case to decide.</p>
    {:else}
      {#each actions as a (a.action)}
        <Button variant={a.variant} onclick={() => (s.dialog = a.action)}>{ACTION[a.action]} <span class="hidden min-[1100px]:inline"><Kbd>{a.key}</Kbd></span></Button>
      {/each}
    {/if}
  </div>
</footer>
