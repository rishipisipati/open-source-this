<script lang="ts">
  import type { Evaluation, MemberBrief } from '../api/types';
  import { memberBg, memberText } from '../visual';

  // Per-member satisfaction from the LAST evaluation response (never computed here).
  let {
    members,
    evaluation,
    pending = false,
    empty = false,
  }: { members: MemberBrief[]; evaluation: Evaluation | null; pending?: boolean; empty?: boolean } = $props();

  const rows = $derived(
    members.map((m) => ({ m, score: evaluation?.satisfaction.find((s) => s.member_id === m.id)?.score ?? 0 })),
  );
  const least = $derived(members.find((m) => m.id === evaluation?.least_happy_member_id) ?? null);
</script>

<div class="transition-opacity {pending ? 'opacity-50' : ''}" aria-busy={pending} data-testid="satisfaction">
  <div role="list" class="grid gap-2.5">
    {#each rows as { m, score } (m.id)}
      <div role="listitem" class="grid grid-cols-[62px_1fr_34px] items-center gap-2">
        <span class="truncate font-semibold {memberText(m.color_index)}">{m.name}</span>
        <div
          role="meter"
          aria-label="{m.name} satisfaction"
          aria-valuenow={score}
          aria-valuemin={0}
          aria-valuemax={100}
          class="relative h-2.5 overflow-hidden rounded-xs bg-surface-3"
        >
          <i class="absolute inset-y-0 left-0 rounded-xs transition-[width] duration-200 {memberBg(m.color_index)}" style="width: {score}%"></i>
        </div>
        <b class="num text-right font-semibold">{score}</b>
      </div>
    {/each}
  </div>
  {#if empty}
    <p class="mt-2 text-2xs text-ink-3">Add stops to see satisfaction.</p>
  {:else if least && members.length > 1}
    <p class="mt-2 text-2xs text-ink-3">{least.name} is least happy. The solver raises this first.</p>
  {/if}
</div>
