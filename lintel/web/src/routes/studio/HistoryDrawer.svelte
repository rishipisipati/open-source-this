<script lang="ts">
  import { onMount } from 'svelte';
  import type { S } from '../../lib/api/client';
  import { api, unwrap } from '../../lib/api/client';
  import Drawer from '../../lib/ui/Drawer.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import ErrorPanel from '../../lib/ui/ErrorPanel.svelte';
  import OutcomeChip from '../../lib/ui/OutcomeChip.svelte';
  import { fmtTime } from '../../lib/util';
  import { condText } from './conditions';

  let { policyId, current, onclose, onrevert }: { policyId: string; current: number; onclose: () => void; onrevert: (v: number) => void } = $props();
  let items = $state<S['VersionSummary'][]>([]);
  let cursor = $state<string | null>(null);
  let loading = $state(true);
  let error = $state(false);
  let viewing = $state<S['PolicyVersion'] | null>(null);
  let viewingNum = $state<number | null>(null);
  let viewLoading = $state<number | null>(null);

  async function load(more = false) {
    loading = true;
    error = false;
    try {
      const r = await unwrap(api.GET('/api/v1/policies/{policyId}/versions', { params: { path: { policyId }, query: { limit: 50, cursor: more ? (cursor ?? undefined) : undefined } } }));
      items = more ? [...items, ...r.items] : r.items;
      cursor = r.next_cursor;
    } catch {
      error = true;
    } finally {
      loading = false;
    }
  }
  async function view(v: number) {
    if (viewingNum === v) {
      viewing = null;
      viewingNum = null;
      return;
    }
    viewingNum = v;
    viewLoading = v;
    try {
      viewing = await unwrap(api.GET('/api/v1/policies/{policyId}/versions/{version}', { params: { path: { policyId, version: v } } }));
    } catch {
      viewing = null;
    } finally {
      viewLoading = null;
    }
  }
  onMount(() => load());
</script>

<Drawer title="Publish history" subtitle="Every published version is kept. Revert loads an old version into the draft." {onclose}>
  <div class="p-5">
    {#if error}
      <ErrorPanel message="Couldn't load history. Try again." onretry={() => load()} />
    {:else if loading && !items.length}
      <div class="space-y-3" aria-busy="true">{#each Array(4) as _, i (i)}<Skeleton class="h-14 w-full" />{/each}</div>
    {:else}
      <ol class="space-y-2">
        {#each items as v (v.version)}
          <li class="rounded-md border border-border bg-raised p-3">
            <div class="flex items-center gap-2">
              <span class="font-mono text-sm font-semibold">v{v.version}</span>
              {#if v.version === current}<Badge tone="success">Published</Badge>{/if}
              {#if v.source_version}<Badge>Revert of v{v.source_version}</Badge>{/if}
              <span class="ml-auto text-xs text-muted">{fmtTime(v.published_at)}</span>
            </div>
            <p class="mt-1 text-sm">{v.summary || `${v.change_count} changes`}</p>
            <p class="text-xs text-muted">by {v.published_by?.display_name ?? 'unknown'}</p>
            <div class="mt-2 flex gap-2">
              <Button size="sm" variant="ghost" loading={viewLoading === v.version} aria-expanded={viewingNum === v.version} onclick={() => view(v.version)}>{viewingNum === v.version ? 'Hide' : 'View'}</Button>
              {#if v.version !== current}<Button size="sm" onclick={() => onrevert(v.version)}>Revert to this version</Button>{/if}
            </div>
            {#if viewing && viewingNum === v.version}
              <ol class="mt-2 space-y-1 border-t border-border pt-2 text-xs">
                {#each viewing.rules as r, i (r.id)}
                  <li class="flex flex-wrap items-center gap-1.5 {r.enabled ? '' : 'opacity-55'}">
                    <span class="font-mono text-faint">{i + 1}</span><span class="font-semibold">{r.name}</span>
                    {#each r.conditions as c (c.field)}<span class="rounded-sm bg-sunken px-1 font-mono">{condText(c)}</span>{/each}
                    <OutcomeChip outcome={r.action.type} factor={r.action.factor} frequency={r.action.frequency} hours={r.action.hours} />
                  </li>
                {/each}
                <li class="flex items-center gap-1.5"><span class="font-mono text-faint">{viewing.rules.length + 1}</span><span class="font-semibold">Default rule</span><OutcomeChip outcome={viewing.default_action.type} factor={viewing.default_action.factor} frequency={viewing.default_action.frequency} hours={viewing.default_action.hours} /></li>
              </ol>
            {/if}
          </li>
        {:else}
          <li class="text-sm text-muted">No versions yet.</li>
        {/each}
      </ol>
      {#if cursor}<Button class="mt-3" loading={loading} onclick={() => load(true)}>Load older versions</Button>{/if}
    {/if}
  </div>
</Drawer>
