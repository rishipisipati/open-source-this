<script lang="ts">
  import { tick } from 'svelte';
  import type { MemberBrief, RankedPlace } from '../api/types';
  import { decimal, km } from '../format';
  import { memberBg, memberShape } from '../visual';

  // Explainable score: the pill opens a popover listing the API's breakdown terms (values, weights, points).
  let { ranked, members }: { ranked: RankedPlace; members: MemberBrief[] } = $props();

  let open = $state(false);
  let btn: HTMLButtonElement | null = $state(null);
  let pop: HTMLDivElement | null = $state(null);
  const uid = $props.id();

  const labels = $derived({
    interest: 'Interest match',
    budget: 'Budget fit',
    distance: ranked.distance_m == null ? 'Distance from stay (no stay)' : `Distance from stay (${km(ranked.distance_m)})`,
    rating: `Rating (${decimal(ranked.place.rating_tenths / 10, 1)})`,
  });
  async function toggle() {
    open = !open;
    if (open) {
      await tick();
      pop?.focus();
    }
  }
  function close() {
    open = false;
    btn?.focus();
  }
  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      close();
    }
  }
  function onwindow(e: MouseEvent) {
    if (open && !(e.target as Element).closest(`[data-sb="${uid}"]`)) open = false;
  }
</script>

<svelte:window onclick={onwindow} />

<span class="relative inline-block" data-sb={uid}>
  <button
    bind:this={btn}
    type="button"
    class="num rounded-pill bg-accent-soft px-2.5 py-0.5 font-semibold text-accent-ink"
    aria-haspopup="dialog"
    aria-expanded={open}
    aria-label="Score {ranked.score}, show breakdown"
    onclick={toggle}>{ranked.score}</button
  >
  {#if open}
    <div
      bind:this={pop}
      role="dialog"
      aria-labelledby="{uid}-t"
      tabindex="-1"
      class="absolute right-0 top-8 z-20 w-70 rounded-md border border-line bg-surface p-3 text-xs shadow-[var(--shadow-3)] outline-none"
      {onkeydown}
    >
      <h3 id="{uid}-t" class="mb-2 text-base">Why {ranked.score}?</h3>
      <ul class="grid gap-2">
        {#each ranked.breakdown.terms as t (t.key)}
          <li>
            <div class="flex justify-between gap-2"><span class="font-semibold">{labels[t.key]}</span><span class="num text-ink-2">×{t.weight} → {t.points} pts</span></div>
            <div class="mt-1 h-1.5 overflow-hidden rounded-xs bg-surface-3" role="meter" aria-label="{labels[t.key]} value" aria-valuenow={t.value} aria-valuemin={0} aria-valuemax={100}>
              <i class="block h-full bg-ink-2" style="width: {t.value}%"></i>
            </div>
            {#if t.key === 'interest'}
              <ul class="mt-1.5 grid gap-1 pl-2">
                {#each ranked.breakdown.members as bm (bm.member_id)}
                  {@const m = members.find((x) => x.id === bm.member_id)}
                  <li class="grid grid-cols-[auto_4rem_1fr_2rem] items-center gap-1.5">
                    <i class="h-2 w-2 {m ? memberBg(m.color_index) : 'bg-ink-3'} {m ? memberShape(m.color_index) : ''}" aria-hidden="true"></i>
                    <span class="truncate">{m?.name ?? `Member ${bm.member_id}`}</span>
                    <span class="h-1 overflow-hidden rounded-xs bg-surface-3"><i class="block h-full {m ? memberBg(m.color_index) : 'bg-ink-3'}" style="width: {bm.value}%"></i></span>
                    <span class="num text-right">{bm.value}</span>
                  </li>
                {/each}
              </ul>
            {/if}
          </li>
        {/each}
      </ul>
      <p class="mt-2 border-t border-line pt-2 text-ink-3">Score = weighted sum. No black-box model.</p>
    </div>
  {/if}
</span>
