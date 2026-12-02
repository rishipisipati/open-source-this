<script lang="ts" module>
  export type FlipFilter = 'all' | 'would_sell' | 'wasted';
</script>

<script lang="ts">
  import type { Flip, ReplayResult } from '../../api/client';
  import Button from '../../components/Button.svelte';
  import Kbd from '../../components/Kbd.svelte';
  import Pill from '../../components/Pill.svelte';
  import Segmented from '../../components/Segmented.svelte';
  import Skeleton from '../../components/Skeleton.svelte';
  import Sparkline from '../../components/Sparkline.svelte';
  import Evidence from '../../components/Evidence.svelte';
  import Icon from '../../components/Icon.svelte';
  import { ACTION_LABEL } from '../../rules/fields';
  import { bps, count, money, date } from '../../format';

  interface Props {
    replay: ReplayResult | null;
    flips: Flip[];
    pending: boolean;
    error: string | null;
    invalid: boolean;
    latency: number | null;
    liveVersion: number | null;
    draftVersion: number;
    filter: FlipFilter;
    focused: number;
    expanded: number[];
    loadingMore: boolean;
    onretry: () => void;
    onmore: () => void;
    onopen: (f: Flip) => void;
  }
  let {
    replay,
    flips,
    pending,
    error,
    invalid,
    latency,
    liveVersion,
    draftVersion,
    filter = $bindable(),
    focused = $bindable(),
    expanded,
    loadingMore,
    onretry,
    onmore,
    onopen,
  }: Props = $props();

  const liveLabel = $derived(liveVersion ? `v${liveVersion}` : 'No rules');
  const b = $derived(replay?.before);
  const a = $derived(replay?.after);
  const roiDelta = $derived(a && b && a.roi_bps !== null && b.roi_bps !== null ? a.roi_bps - b.roi_bps : null);
  const optionEls: HTMLLIElement[] = $state([]);

  export function focusFlip(i: number): void {
    optionEls[i]?.focus();
    optionEls[i]?.scrollIntoView({ block: 'nearest' });
  }

  function changeClass(delta: number, goodWhenUp: boolean | null): string {
    if (delta === 0 || goodWhenUp === null) return 'text-fg';
    return delta > 0 === goodWhenUp ? 'text-success-fg' : 'text-danger-fg';
  }
  function outcome(f: Flip): { text: string; tone: string } {
    const est = f.outcome.basis === 'estimated' ? ' (est.)' : '';
    if (f.outcome.basis === 'none') return { text: 'no history', tone: 'text-fg-muted' };
    if (f.outcome.sold_gmv_cents > 0) return { text: `sold ${money(f.outcome.sold_gmv_cents)}${est}`, tone: 'text-success-fg' };
    return {
      text: `posted ${count(f.outcome.posted_videos)} videos, ${money(-f.outcome.wasted_cost_cents)}${est}`,
      tone: 'text-danger-fg',
    };
  }
  const verb = (s: 'approved' | 'rejected') => (s === 'approved' ? 'Approve' : 'Reject');
</script>

<aside aria-label="Replay, last 90 days" class="flex w-(--layout-replay) shrink-0 flex-col border-l border-border bg-surface max-[1100px]:w-[22rem]">
  <div class="relative shrink-0 px-5 pt-4 pb-3">
    <div class="flex items-center justify-between">
      <h2 class="text-base font-semibold">Replay, last 90 days</h2>
      {#if latency !== null}
        <span class="num flex items-center gap-1.5 text-xs text-fg-muted" title="Round trip; server compute {replay?.elapsed_ms ?? '—'} ms">
          <span class="size-1.5 rounded-full {error ? 'bg-danger' : 'bg-success'}" aria-hidden="true"></span>{latency} ms
        </span>
      {/if}
    </div>
    <p class="text-sm text-fg-muted">
      {#if replay}{count(replay.request_count)} real requests, {liveLabel} (live) vs draft v{draftVersion}{:else}Replaying requests...{/if}
    </p>
    {#if pending}<div class="progress-line" aria-hidden="true"></div>{/if}
  </div>

  <div class="min-h-0 flex-1 overflow-y-auto" aria-busy={pending}>
    {#if error}
      <div class="mx-5 flex flex-col items-start gap-2 rounded-md border border-danger/40 bg-danger-subtle p-4 text-sm text-danger-fg" role="alert">
        <p>Replay failed. Your draft is safe. Retry</p>
        {#if error !== 'failed'}<p class="num text-xs">{error}</p>{/if}
        <Button size="sm" onclick={onretry}>Retry</Button>
      </div>
    {:else if invalid}
      <p class="mx-5 rounded-md border border-warn bg-warn-subtle p-3 text-sm text-warn-fg">Fix the highlighted values to replay the draft.</p>
    {/if}

    {#if !replay && !error}
      <div class="flex flex-col gap-3 px-5" aria-busy="true">
        <Skeleton class="h-40" /><Skeleton class="h-20" /><Skeleton class="h-16" /><Skeleton class="h-16" />
      </div>
    {:else if replay && a && b}
      <div class="flex flex-col gap-4 px-5 pb-4 transition-opacity {pending ? 'opacity-60' : ''}">
        <table class="w-full overflow-hidden rounded-md border border-border text-sm" data-testid="replay-compare">
          <caption class="sr-only">Live versus draft over the last 90 days</caption>
          <thead class="bg-surface-sunken">
            <tr>
              <th scope="col" class="label h-7 px-3 text-left">Metric</th>
              <th scope="col" class="label px-2 text-right">{liveVersion ? `v${liveVersion}` : 'Live'}</th>
              <th scope="col" class="label px-2 text-right">v{draftVersion}</th>
              <th scope="col" class="label px-3 text-right">Change</th>
            </tr>
          </thead>
          <tbody class="num">
            {#each [
              { label: 'Approved', b: count(b.approved), a: count(a.approved), d: a.approved - b.approved, dt: count(a.approved - b.approved, true), good: null },
              { label: 'Sample spend', b: money(b.sample_spend_cents), a: money(a.sample_spend_cents), d: a.sample_spend_cents - b.sample_spend_cents, dt: money(a.sample_spend_cents - b.sample_spend_cents, 'aggregate', true), good: false },
              { label: 'Attributed GMV', b: money(b.attributed_gmv_cents), a: money(a.attributed_gmv_cents), d: a.attributed_gmv_cents - b.attributed_gmv_cents, dt: money(a.attributed_gmv_cents - b.attributed_gmv_cents, 'aggregate', true), good: true },
              { label: 'Posted rate', b: bps(b.posted_rate_bps), a: bps(a.posted_rate_bps), d: (a.posted_rate_bps ?? 0) - (b.posted_rate_bps ?? 0), dt: bps((a.posted_rate_bps ?? 0) - (b.posted_rate_bps ?? 0), 'pts', true), good: true },
            ] as row (row.label)}
              <tr class="border-t border-border">
                <th scope="row" class="h-9 px-3 text-left font-sans font-normal">{row.label}</th>
                <td class="px-2 text-right text-fg-muted">{row.b}</td>
                <td class="px-2 text-right">{row.a}</td>
                <td class="px-3 text-right {changeClass(row.d, row.good)}">{row.d === 0 ? '0' : row.dt}</td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if a.estimated_gmv_cents > 0}
          <p class="-mt-2 text-xs text-fg-muted">Draft GMV includes <span class="num">{money(a.estimated_gmv_cents)}</span> estimated from creators' other samples.</p>
        {/if}

        <div class="flex items-center gap-4 overflow-hidden rounded-md bg-accent-subtle px-4 py-3" data-testid="roi-delta">
          <span class="num shrink-0 text-[2rem] leading-none font-medium text-accent-fg">{roiDelta === null ? '—' : bps(roiDelta, 'roi', true)}</span>
          <div class="text-sm text-accent-fg">
            <div>ROI delta</div>
            <div class="num whitespace-nowrap">{bps(b.roi_bps, 'roi')} to {bps(a.roi_bps, 'roi')}</div>
          </div>
          <div class="ml-auto shrink-0">
            <Sparkline
              width={88}
              height={32}
              label="Weekly ROI, draft solid, live dashed"
              series={[{ values: replay.weekly.map((w) => w.before_roi_bps), dashed: true }, { values: replay.weekly.map((w) => w.after_roi_bps) }]}
            />
          </div>
        </div>

        <div class="flex items-center justify-between">
          <h3 class="label flex items-center gap-2">Verdicts that flip <span class="num text-sm font-medium text-fg normal-case">{count(replay.flips.total)}</span></h3>
          <Segmented label="Flip filter" size="sm" bind:value={filter} options={[{ value: 'all', label: 'All' }, { value: 'would_sell', label: 'Would sell' }, { value: 'wasted', label: 'Wasted' }]} />
        </div>

        {#if flips.length === 0}
          <p class="py-6 text-center text-sm text-fg-muted">No verdicts change with this draft.</p>
        {:else}
          <ul role="listbox" aria-label="Verdicts that flip" class="-mx-5 flex flex-col" data-testid="flip-list">
            {#each flips as f, i (f.request_id)}
              {@const o = outcome(f)}
              <li
                bind:this={optionEls[i]}
                role="option"
                aria-selected={i === focused}
                tabindex={i === focused ? 0 : -1}
                class="flex cursor-pointer flex-col gap-1.5 border-b border-border px-5 py-3 focus:outline-none focus-visible:shadow-[inset_0_0_0_2px_var(--color-focus)]
                  {i === focused ? 'bg-accent-subtle' : 'hover:bg-surface-sunken'}"
                onclick={() => (focused = i)}
                ondblclick={() => onopen(f)}
                onkeydown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    onopen(f);
                  }
                }}
              >
                <div class="flex items-center gap-2">
                  <span class="num font-[550]">@{f.creator.handle}</span>
                  <span class="text-xs text-fg-muted">{f.creator.tier}</span>
                  <span class="ml-auto">
                    <Pill tone={f.to === 'approved' ? 'success' : 'danger'} dot={false}>{verb(f.from)} → {verb(f.to)}</Pill>
                  </span>
                </div>
                <div class="flex items-center justify-between gap-2 text-sm">
                  <span class="truncate text-fg-muted">{f.product.name}</span>
                  <span class="num shrink-0 {o.tone}">{o.text}</span>
                </div>
                <Evidence conditions={f.trace.conditions} highlightChanged />
                {#if expanded.includes(f.request_id)}
                  <dl class="mt-1 grid grid-cols-[7rem_1fr] gap-x-3 gap-y-1 rounded-sm bg-surface-sunken p-2.5 text-xs">
                    <dt class="text-fg-muted">Draft verdict</dt><dd>{ACTION_LABEL[f.trace.action]}{f.trace.matched_rule_name ? `, ${f.trace.matched_rule_name}` : ', fallthrough'}</dd>
                    <dt class="text-fg-muted">Requested</dt><dd class="num">{date(f.requested_at)}</dd>
                    <dt class="text-fg-muted">Outcome basis</dt><dd>{f.outcome.basis === 'realized' ? 'Realized (sample shipped)' : f.outcome.basis === 'estimated' ? "Estimated from creator's other samples" : 'No history'}</dd>
                    <dt class="text-fg-muted">Videos posted</dt><dd class="num">{count(f.outcome.posted_videos)}</dd>
                  </dl>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}
  </div>

  <div class="flex h-11 shrink-0 items-center gap-3 border-t border-border px-5 text-xs text-fg-muted">
    <span class="flex items-center gap-1"><Kbd keys={['j', 'k']} /> move</span>
    <span class="flex items-center gap-1"><Kbd keys="e" /> explain</span>
    <span class="flex items-center gap-1"><Kbd keys="↵" /> creator</span>
    {#if replay}
      <span class="ml-auto whitespace-nowrap tabular-nums">{flips.length} of {count(replay.flips.total)} shown</span>
      {#if flips.length < replay.flips.total}
        <button type="button" class="flex h-7 items-center gap-1 font-[550] text-accent-fg hover:underline" onclick={onmore} disabled={loadingMore}>
          {#if loadingMore}Loading{:else}More <Icon name="chevron" size={12} />{/if}
        </button>
      {/if}
    {/if}
  </div>
</aside>
