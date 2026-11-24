<script lang="ts">
  // The Vow (spec 5.5): live evidence that the server keeps nothing. Polls /api/vow every 2 s.
  import { onMount } from 'svelte';
  import { api, unwrap } from '../lib/api/client';
  import type { VowStatus } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { shortcutOk } from '../lib/keys';
  import { bytes, clock, dateTime, int } from '../lib/format';
  import Button from '../lib/components/Button.svelte';
  import Badge from '../lib/components/Badge.svelte';
  import Kbd from '../lib/components/Kbd.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';

  const vow = new Resource<VowStatus>(() => unwrap(api.GET('/api/vow')));
  let announce = $state('');
  const v = $derived(vow.data);

  onMount(() => {
    void vow.load();
    const t = setInterval(() => {
      if (document.visibilityState === 'visible') void vow.load();
    }, 2000);
    return () => clearInterval(t);
  });

  async function refresh() {
    announce = '';
    await vow.load();
    if (!vow.error) announce = 'Updated';
  }

  function onkeydown(e: KeyboardEvent) {
    if (!shortcutOk(e)) return;
    if (e.key === 'r') {
      e.preventDefault();
      void refresh();
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="mx-auto flex w-full max-w-[1100px] flex-col gap-5 px-4 py-6 md:px-6">
  <header class="flex flex-wrap items-end justify-between gap-3">
    <div>
      <h1 class="font-display text-3xl">The Vow</h1>
      <p class="mt-1 font-display text-lg text-ink-2">This server keeps no memory of your calls. Here is the evidence.</p>
    </div>
    <div class="flex items-center gap-3">
      <span class="text-xs text-ink-3" role="status">{announce}</span>
      <Button onclick={refresh} aria-keyshortcuts="r">Refresh <Kbd>r</Kbd></Button>
    </div>
  </header>

  {#if vow.error && !v}
    <ErrorState title="Could not read the server's state." message="The evidence did not arrive." retryLabel="Try again" onretry={refresh} />
  {:else if !v}
    <div class="grid gap-4 md:grid-cols-2" aria-busy="true">
      {#each [0, 1, 2, 3] as i (i)}
        <div class="u-card flex h-44 flex-col gap-3 p-5"><Skeleton width="40%" height={14} /><Skeleton width="70%" /><Skeleton width="55%" /></div>
      {/each}
    </div>
  {:else}
    {#if vow.error}
      <ErrorState compact title="Could not read the server's state." message="Showing the last reading." retryLabel="Try again" onretry={refresh} />
    {/if}
    <div class="grid gap-4 md:grid-cols-2">
      <section class="u-card flex flex-col gap-3 p-5" aria-labelledby="vow-now">
        <h2 id="vow-now" class="text-xl">Right now</h2>
        <p class="flex items-baseline gap-2">
          <span class="num text-3xl" data-testid="active-calls">{int(v.active_calls)}</span>
          <span class="text-ink-2">{v.active_calls === 1 ? 'call open' : 'calls open'}</span>
        </p>
        {#if v.calls.length === 0}
          <p class="text-ink-2">No call is open. The server holds nothing.</p>
        {:else}
          <ul class="flex flex-col gap-1.5" aria-live="off" aria-label="Bytes resident per call">
            {#each v.calls as c (c.ref)}
              <li class="num flex items-center justify-between gap-3 rounded-sm bg-surface-2 px-3 py-1.5 text-xs">
                <span>{c.ref}{#if c.mine}<span class="ml-2 font-sans text-accent-ink">yours</span>{/if}</span>
                <span class="text-ink-2">{clock(c.elapsed_ms)}</span>
                <span>{bytes(c.total_bytes)}</span>
              </li>
            {/each}
          </ul>
        {/if}
        <p class="mt-auto text-xs text-ink-3">No content, bytes only. Audio and context are counted, never shown.</p>
      </section>

      <section class="u-card flex flex-col gap-3 p-5" aria-labelledby="vow-where">
        <h2 id="vow-where" class="text-xl">Where it could live</h2>
        <ul class="flex flex-wrap gap-1.5" aria-label="Tables found">
          {#each v.tables.found as t (t)}
            <li class="num rounded-sm border border-line px-2 py-0.5 text-xs {v.tables.unexpected.includes(t) ? 'border-danger text-danger-ink' : ''}">{t}</li>
          {/each}
        </ul>
        {#if v.tables.matches && v.tables.columns_match}
          <p class="flex items-center gap-2"><Badge tone="ok" dot>Verified</Badge> Matches the allowlist. No table can hold a conversation.</p>
        {:else}
          <p class="flex flex-wrap items-center gap-2">
            <Badge tone="danger" dot>Mismatch</Badge>
            {#if v.tables.unexpected.length}Unexpected: <span class="num">{v.tables.unexpected.join(', ')}</span>.{/if}
            {#if v.tables.missing.length}Missing: <span class="num">{v.tables.missing.join(', ')}</span>.{/if}
            {#if !v.tables.columns_match}A column is outside the allowlist.{/if}
          </p>
        {/if}
        <p class="mt-auto text-xs text-ink-3">Allowlist: <span class="num">{v.tables.allowlist.join(', ')}</span>. Checked {dateTime(v.tables.checked_at)} UTC.</p>
      </section>

      <section class="u-card flex flex-col gap-3 p-5" aria-labelledby="vow-logs">
        <h2 id="vow-logs" class="text-xl">Logs</h2>
        <p class="font-display text-base">{v.logs.policy}</p>
        <dl class="grid grid-cols-[1fr_auto] gap-x-3 gap-y-1.5 text-xs">
          <dt class="text-ink-2">Level for content-adjacent targets</dt><dd class="num">{v.logs.level}</dd>
          <dt class="text-ink-2">Request bodies logged</dt><dd>{v.logs.request_bodies_logged ? 'yes' : 'no'}</dd>
          <dt class="text-ink-2">Query strings logged</dt><dd>{v.logs.query_strings_logged ? 'yes' : 'no'}</dd>
        </dl>
        <p class="mt-auto text-xs text-ink-3">Last verified at startup, {dateTime(v.logs.verified_at)} UTC.</p>
      </section>

      <section class="u-card flex flex-col gap-3 p-5" aria-labelledby="vow-forgotten">
        <h2 id="vow-forgotten" class="text-xl">Forgotten since boot</h2>
        <p class="flex items-baseline gap-2">
          <span class="num text-3xl" data-testid="wipes">{int(v.wipes_since_boot)}</span>
          <span class="text-ink-2">{v.wipes_since_boot === 1 ? 'call wiped' : 'calls wiped'}</span>
        </p>
        <p class="text-ink-2">
          A count only. Receipts are not kept here either.
          {v.wipe_unloads_model ? 'Each wipe also unloads the model cache.' : 'The model cache is kept between calls by setting.'}
        </p>
        <p class="mt-auto text-xs text-ink-3">Up since {dateTime(v.booted_at)} UTC · mode <span class="num">{v.mode}</span>.</p>
      </section>
    </div>
  {/if}
</div>
