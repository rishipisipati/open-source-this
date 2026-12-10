<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap } from '../lib/api/client';
  import type { WorkspaceList, WorkspaceStatus } from '../lib/api/types';
  import { Resource } from '../lib/stores/resource.svelte';
  import { router } from '../lib/router.svelte';
  import Button from '../lib/components/Button.svelte';
  import Badge, { type Tone } from '../lib/components/Badge.svelte';
  import SkillBar from '../lib/components/SkillBar.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorState from '../lib/components/ErrorState.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';

  const res = new Resource<WorkspaceList>(() => unwrap(api.GET('/api/workspaces')));
  onMount(() => void res.load());

  const STATUS: Record<WorkspaceStatus, { label: string; tone: Tone; action: string }> = {
    not_started: { label: 'Not started', tone: 'neutral', action: 'Start workspace' },
    in_progress: { label: 'In progress', tone: 'info', action: 'Open workspace' },
    mastered: { label: 'Mastered', tone: 'ok', action: 'Review workspace' },
  };
  const open = (id: number) => router.go(`/solver?w=${id}`);
</script>

<div class="mx-auto flex w-full max-w-[1200px] flex-col gap-6 px-6 py-8">
  <h1 class="text-xl font-semibold">Workspaces</h1>

  {#if res.error && !res.data}
    <ErrorState title="Workspaces did not load" message="The server did not answer. Try again." onretry={() => res.load()} />
  {:else if !res.data}
    <ul class="grid grid-cols-[repeat(auto-fill,minmax(360px,1fr))] gap-6" aria-busy="true" aria-label="Loading workspaces">
      {#each [0, 1, 2, 3] as i (i)}
        <li class="u-card flex flex-col gap-4 p-6" aria-hidden="true">
          <Skeleton width="50%" height={18} />
          <Skeleton width="100%" /><Skeleton width="100%" /><Skeleton width="80%" />
        </li>
      {/each}
    </ul>
  {:else if res.data.workspaces.length === 0}
    <div class="u-card">
      <EmptyState title="No workspaces yet" message="Ask your teacher to add a class, then reload this page.">
        {#snippet action()}<Button onclick={() => location.reload()}>Reload page</Button>{/snippet}
      </EmptyState>
    </div>
  {:else}
    {@const cur = res.data.current}
    {#if cur}
      <section class="u-card flex flex-wrap items-center justify-between gap-4 p-6" aria-labelledby="continue-h">
        <div class="min-w-0">
          <h2 id="continue-h" class="text-base font-semibold">Continue: {cur.workspace_name}</h2>
          <p class="u-eq mt-1 text-ink-2">{cur.equation.display}</p>
        </div>
        <Button variant="primary" size="lg" onclick={() => open(cur.workspace_id)}>Continue problem</Button>
      </section>
    {/if}
    <ul class="grid grid-cols-[repeat(auto-fill,minmax(360px,1fr))] gap-6">
      {#each res.data.workspaces as w (w.id)}
        {@const st = STATUS[w.status]}
        <li class="u-card flex flex-col gap-4 p-6">
          <div class="flex items-center justify-between gap-3">
            <h2 class="text-lg font-semibold">{w.name}</h2>
            <Badge tone={st.tone}>{st.label}</Badge>
          </div>
          <div class="flex flex-1 flex-col gap-1">
            {#each w.skills as s (s.skill.id)}
              <SkillBar name={s.skill.name} p={s.p_l} mastered={s.mastered} />
            {/each}
          </div>
          <div>
            <Button onclick={() => open(w.id)} aria-label="{st.action}: {w.name}">{st.action}</Button>
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>
