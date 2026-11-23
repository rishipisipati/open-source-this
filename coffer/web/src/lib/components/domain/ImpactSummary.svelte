<script lang="ts">
  import type { ReachPreview, Label } from '../../api/types';
  import type { ApiError } from '../../api/client';
  import LabelPill from '../ui/LabelPill.svelte';
  import { LABELS, labelName, num, plural } from '../../format';

  /** Renders an API blast-radius preview. Every number shown comes from POST /reach/preview. */
  let {
    preview,
    loading = false,
    error = null,
    showMembers = true,
    lossVerb = 'would become unreachable',
    gainVerb = 'would become reachable',
  }: {
    preview: ReachPreview | null;
    loading?: boolean;
    error?: ApiError | null;
    showMembers?: boolean;
    lossVerb?: string;
    gainVerb?: string;
  } = $props();

  const gained = $derived(preview?.files_gained.total ?? 0);
  const lost = $derived(preview?.files_lost.total ?? 0);
  const isLoss = $derived(lost > 0 && gained === 0);
  const big = $derived(isLoss ? lost : gained);
  const byLabel = $derived.by(() => {
    if (!preview) return [] as { label: Label; n: number }[];
    const src = isLoss ? preview.files_lost.by_label : preview.files_gained.by_label;
    return LABELS.map((l) => ({ label: l, n: src[l] })).filter((r) => r.n > 0);
  });
  const pa = $derived(preview?.principals_affected);
  const members = $derived.by(() => {
    if (!pa) return '';
    const parts: string[] = [];
    if (pa.users) parts.push(`${plural(pa.users, 'person', 'people')}${pa.guests ? ` (${pa.guests} ${pa.guests === 1 ? 'guest' : 'guests'})` : ''}`);
    if (pa.agents) parts.push(plural(pa.agents, 'agent'));
    return parts.join(', ');
  });

  function sampleLine(paths: string[], count: number): string {
    if (!paths.length) return '';
    const first = paths[0]!.replace(/^\//, '');
    const more = count - 1;
    return more > 0 ? `${first} and ${num(more)} more stay out of reach.` : `${first} stays out of reach.`;
  }
</script>

<div aria-live="polite" class="flex flex-col">
  {#if error}
    <p role="alert" class="rounded-md bg-danger-soft px-3 py-2 text-sm text-danger">{error.detail}</p>
  {:else if loading || !preview}
    <div aria-hidden="true" class="flex flex-col gap-3">
      <span class="skeleton h-10 w-44 rounded-md"></span>
      <span class="skeleton h-3 w-56 rounded-sm"></span>
      <span class="skeleton mt-2 h-7 w-full rounded-sm"></span>
      <span class="skeleton h-7 w-full rounded-sm"></span>
      <span class="skeleton h-16 w-full rounded-md"></span>
    </div>
    <span class="sr-only" role="status">Computing preview</span>
  {:else}
    <p class="font-display text-3xl font-semibold tracking-tight {isLoss ? 'text-danger' : 'text-accent-ink'}" data-testid="impact-total">
      {isLoss ? '−' : '+'}{num(big)} files
    </p>
    <p class="mt-1 text-sm text-muted">
      {isLoss ? lossVerb : gainVerb}{showMembers && members ? ` · ${members}` : ''}
    </p>
    {#if gained > 0 && lost > 0}
      <p class="mt-1 text-sm text-danger">−{num(lost)} files would become unreachable</p>
    {/if}
    <ul class="mt-3 flex flex-col">
      {#each byLabel as r (r.label)}
        <li class="flex h-9 items-center justify-between border-t border-line">
          <LabelPill label={r.label} />
          <span class="font-mono text-sm tabular">{isLoss ? '−' : '+'}{num(r.n)}</span>
        </li>
      {/each}
      <li class="flex h-9 items-center justify-between border-y border-line text-sm text-muted">
        <span>Already reachable</span>
        <span class="font-mono text-sm text-ink tabular">{num(preview.already_reachable)}</span>
      </li>
    </ul>
    {#each preview.blocked as b (`${b.reason}-${b.label}`)}
      <details class="relative mt-3 overflow-hidden rounded-md border border-blocked bg-raised">
        <span class="hatch-blocked absolute inset-y-0 left-0 w-1.25" aria-hidden="true"></span>
        <summary class="cursor-pointer list-none py-2 pr-2.5 pl-3.5">
          <span class="block font-mono text-sm font-bold text-blocked">{num(b.count)} {b.label ? labelName(b.label) : 'files'} blocked by rule</span>
          <span class="mt-0.5 block text-xs leading-5 text-muted">{`${b.detail}. ${sampleLine(b.sample_paths, b.count)}`.trim()}</span>
        </summary>
        {#if b.sample_paths.length}
          <ul class="flex flex-col gap-0.5 border-t border-blocked/40 py-2 pr-2.5 pl-3.5 font-mono text-xs text-ink">
            {#each b.sample_paths as p (p)}<li class="truncate">{p}</li>{/each}
          </ul>
        {/if}
      </details>
    {/each}
    {#if preview.links_newly_blocked || preview.links_newly_unblocked}
      <p class="mt-3 text-sm text-muted">
        {#if preview.links_newly_blocked}{plural(preview.links_newly_blocked, 'share link')} become blocked.{/if}
        {#if preview.links_newly_unblocked} {plural(preview.links_newly_unblocked, 'share link')} become active again.{/if}
      </p>
    {/if}
  {/if}
</div>
