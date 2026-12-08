<script lang="ts">
  import type { S } from '../api/client';
  import { clock, int } from '../format';
  import Icon from './Icon.svelte';

  interface Props {
    snap: S['Snapshot'] | null;
    loading: boolean;
    failed: boolean;
    onretry: () => void;
  }
  let { snap, loading, failed, onretry }: Props = $props();

  // Flash only after the first snapshot has rendered, so values that change flash, not the first paint.
  let armed = $state(false);
  $effect(() => {
    if (snap && !armed) setTimeout(() => (armed = true), 0);
  });
  const fl = $derived(armed ? 'flash' : '');

  const buyback = $derived.by(() => {
    if (!snap) return { text: '–', cls: 'text-muted' };
    if (snap.buyback.available) return { text: 'Ready', cls: 'text-good' };
    if (snap.buyback.cooldown_s > 0) return { text: `Cooldown ${clock(snap.buyback.cooldown_s)}`, cls: 'text-warn' };
    return { text: `Needs ${int(snap.buyback.cost)}`, cls: 'text-warn' };
  });

  type Item = S['ItemRef'];
</script>

{#snippet slot(it: Item, prefix?: string)}
  {#if it}
    <li class="truncate text-sm">
      {#if prefix}<span class="mr-1 text-muted">{prefix}</span>{/if}{#key it.name}<span class="rounded-sm {fl}">{it.display_name}</span>{/key}
    </li>
  {:else}
    <li class="truncate rounded-sm border border-dashed border-line-strong px-2 text-sm text-muted">
      {#if prefix}<span class="mr-1">{prefix}</span>{/if}empty
    </li>
  {/if}
{/snippet}

{#snippet stat(label: string, value: string, cls = '')}
  <div class="min-w-0">
    <dt class="text-sm text-muted">{label}</dt>
    <dd class="num text-xl font-semibold {cls}">{#key value}<span class="rounded-sm {fl}">{value}</span>{/key}</dd>
  </div>
{/snippet}

<section aria-labelledby="snap-title" aria-live="off" class="relative overflow-hidden rounded-lg border border-line bg-surface p-5">
  {#if loading}<div class="progress-line" aria-hidden="true"></div>{/if}
  <div class="mb-4 flex items-baseline justify-between">
    <h2 id="snap-title" class="text-base font-semibold">Snapshot</h2>
    <span class="num-mono text-muted">{snap ? clock(snap.t) : '–'}</span>
  </div>

  {#if failed}
    <p class="mb-3 flex items-center gap-2 text-sm text-bad">
      <Icon name="alert" size={14} />Couldn't load this second.
      <button type="button" class="font-medium text-accent underline-offset-2 hover:underline" onclick={onretry}>Retry</button>
    </p>
  {/if}

  {#if snap}
    <div class="transition-opacity duration-100 {loading ? 'opacity-60' : ''}">
      <dl class="grid grid-cols-3 gap-x-3 gap-y-3">
        {@render stat('Level', String(snap.level))}
        {@render stat('K / D / A', `${snap.kills} / ${snap.deaths} / ${snap.assists}`)}
        {@render stat('LH / DN', `${snap.last_hits} / ${snap.denies}`)}
        {@render stat('Net worth', int(snap.net_worth))}
        {@render stat('Gold', int(snap.gold))}
        {@render stat('Buyback', buyback.text, buyback.cls)}
        {@render stat('GPM', int(snap.gpm))}
        {@render stat('XPM', int(snap.xpm))}
        {@render stat('Status', snap.alive ? 'Alive' : `Dead ${snap.respawn_seconds}s`, snap.alive ? '' : 'text-bad')}
      </dl>
      <p class="num mt-2 text-xs text-muted">
        {int(snap.gold_reliable)} reliable, {int(snap.gold_unreliable)} unreliable{snap.exact ? '' : '. Nearest earlier second'}
      </p>

      <h3 class="label mt-4 mb-2">Inventory</h3>
      <ul class="grid grid-cols-2 gap-x-3 gap-y-1.5">
        {#each snap.inventory.slots as it, i (i)}{@render slot(it)}{/each}
      </ul>
      <h3 class="label mt-3 mb-2">Backpack</h3>
      <ul class="grid grid-cols-2 gap-x-3 gap-y-1.5">
        {#each snap.inventory.backpack as it, i (i)}{@render slot(it)}{/each}
      </ul>
      <ul class="mt-3 grid grid-cols-2 gap-x-3 gap-y-1.5">
        {@render slot(snap.inventory.teleport, 'TP')}
        {@render slot(snap.inventory.neutral, 'Neutral')}
      </ul>
    </div>
  {:else if !failed}
    <div class="flex flex-col gap-3" aria-hidden="true">
      <div class="skeleton h-10"></div>
      <div class="skeleton h-10"></div>
      <div class="skeleton h-24"></div>
    </div>
  {/if}
</section>
