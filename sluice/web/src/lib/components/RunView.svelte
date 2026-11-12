<script lang="ts">
  import { tasksFrom, type Runtime } from '../runtime';
  import { studio } from '../studio.svelte';
  import type { Instance, Process, Task } from '../types';
  import FormView from './FormView.svelte';
  import Icon from './Icon.svelte';

  let { runtime }: { runtime: Runtime } = $props();

  let defs = $state<Process[]>([]);
  let runs = $state<Instance[]>([]);
  let selectedTask = $state<string | null>(null);
  let selectedRun = $state<string | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let roleFilter = $state<string>('All');

  const defMap = $derived(new Map(defs.map((d) => [`${d.id}@${d.version}`, d])));
  const latest = $derived(
    defs.filter((d) => d.id === studio.activeId).sort((a, b) => b.version - a.version)[0] as Process | undefined
  );
  const tasks = $derived(tasksFrom(runs, defMap));
  const roles = $derived(['All', ...new Set(tasks.map((t) => t.assignee ?? 'Unassigned'))]);
  const visibleTasks = $derived(roleFilter === 'All' ? tasks : tasks.filter((t) => (t.assignee ?? 'Unassigned') === roleFilter));
  const task = $derived<Task | undefined>(tasks.find((t) => t.instanceId === selectedTask) ?? undefined);
  const run = $derived(runs.find((r) => r.id === (selectedRun ?? selectedTask)));
  const dirty = $derived(
    !latest ||
      JSON.stringify({ n: studio.active.nodes, e: studio.active.edges, name: studio.active.name }) !==
        JSON.stringify({ n: latest.nodes, e: latest.edges, name: latest.name })
  );
  const stats = $derived({
    open: runs.filter((r) => r.status === 'waiting').length,
    done: runs.filter((r) => r.status === 'completed').length,
    failed: runs.filter((r) => r.status === 'failed').length
  });

  async function refresh() {
    try {
      [defs, runs] = await Promise.all([runtime.published(), runtime.instances()]);
      error = null;
    } catch (e) {
      error = (e as Error).message;
    }
  }
  async function guarded(fn: () => Promise<void>) {
    busy = true;
    try {
      await fn();
    } catch (e) {
      studio.notify((e as Error).message, 'err');
    } finally {
      busy = false;
    }
  }
  function publish() {
    return guarded(async () => {
      if (studio.issues.some((i) => i.level === 'error')) throw new Error('Fix the errors on the canvas before publishing');
      const snap = await runtime.publish(studio.active);
      studio.active.version = snap.version;
      studio.notify(`Published “${snap.name}” v${snap.version}`);
      await refresh();
    });
  }
  function start() {
    return guarded(async () => {
      const inst = await runtime.start(studio.activeId);
      await refresh();
      if (inst.status === 'waiting') {
        selectedTask = inst.id;
        selectedRun = null;
      } else {
        selectedRun = inst.id;
        selectedTask = null;
      }
      studio.notify(`Started run ${inst.id.slice(-6)}`);
    });
  }
  function complete(data: Record<string, unknown>) {
    const id = selectedTask;
    if (!id) return;
    return guarded(async () => {
      const inst = await runtime.complete(id, data);
      await refresh();
      const nextTask = tasksFrom(runs, defMap).find((t) => t.instanceId === inst.id);
      if (nextTask) selectedTask = inst.id;
      else {
        selectedTask = null;
        selectedRun = inst.id;
      }
      studio.notify(inst.status === 'completed' ? 'Run finished' : 'Task completed');
    });
  }

  $effect(() => {
    void runtime;
    refresh();
    if (runtime.kind !== 'server') return;
    const t = setInterval(refresh, 4000);
    return () => clearInterval(t);
  });

  function ago(iso: string) {
    const s = Math.max(0, (Date.now() - new Date(iso).getTime()) / 1000);
    if (s < 60) return `${Math.floor(s)}s`;
    if (s < 3600) return `${Math.floor(s / 60)}m`;
    if (s < 86400) return `${Math.floor(s / 3600)}h`;
    return `${Math.floor(s / 86400)}d`;
  }
  const DOT: Record<string, string> = {
    running: 'bg-tide-400',
    waiting: 'bg-brass-400',
    completed: 'bg-tide-400/50',
    failed: 'bg-coral-400'
  };
</script>

<div class="flex h-full min-w-0 flex-1 flex-col">
  <!-- deploy bar -->
  <div class="flex flex-wrap items-center gap-3 border-b border-ink-700 bg-ink-850/60 px-5 py-3">
    <div class="flex min-w-0 items-center gap-3">
      <div class="grid size-9 place-items-center rounded-xl bg-tide-400/10 text-tide-300"><Icon name="layers" size={18} /></div>
      <div class="min-w-0">
        <div class="truncate text-[15px] font-semibold">{studio.active.name}</div>
        <div class="text-[12px] text-mist-400">
          {#if latest}
            Live version <span class="font-mono text-mist-300">v{latest.version}</span>
            {#if dirty}· <span class="text-brass-300">canvas has unpublished changes</span>{:else}· up to date{/if}
          {:else}
            Not published yet
          {/if}
        </div>
      </div>
    </div>
    <div class="ml-auto flex items-center gap-2">
      <button class="btn" onclick={publish} disabled={busy || (!dirty && !!latest)}><Icon name="upload" size={15} /> {latest ? 'Publish changes' : 'Publish'}</button>
      <button class="btn-primary" onclick={start} disabled={busy || !latest}><Icon name="play" size={13} /> Start a run</button>
    </div>
  </div>

  {#if error}
    <div class="mx-5 mt-3 flex items-center gap-2 rounded-xl border border-coral-400/40 bg-coral-400/5 px-3 py-2 text-[13px] text-coral-400">
      <Icon name="alert" /> {error}
      <button class="btn-ghost ml-auto !py-0.5 text-xs" onclick={refresh}>Retry</button>
    </div>
  {/if}

  <div class="grid min-h-0 flex-1 grid-cols-1 gap-px bg-ink-700 lg:grid-cols-[300px_minmax(0,1fr)_300px]">
    <!-- Inbox -->
    <section class="flex min-h-0 flex-col bg-ink-900" aria-label="Inbox">
      <header class="flex items-center gap-2 px-4 pt-4 pb-2">
        <Icon name="inbox" class="text-brass-300" />
        <h2 class="text-[13px] font-semibold">Inbox</h2>
        <span class="rounded-full bg-brass-400/15 px-1.5 text-[11px] font-semibold text-brass-300 tabular-nums">{tasks.length}</span>
      </header>
      {#if roles.length > 2}
        <div class="flex flex-wrap gap-1 px-4 pb-2">
          {#each roles as r (r)}
            <button
              class="rounded-full border px-2 py-0.5 text-[11px] transition {roleFilter === r ? 'border-tide-400/60 bg-tide-400/10 text-tide-300' : 'border-ink-600 text-mist-400 hover:text-mist-100'}"
              onclick={() => (roleFilter = r)}>{r}</button
            >
          {/each}
        </div>
      {/if}
      <ul class="flex flex-1 flex-col gap-1.5 overflow-y-auto px-3 pb-3">
        {#each visibleTasks as t (t.instanceId)}
          {@const on = t.instanceId === selectedTask}
          <li class="rise">
            <button
              class="w-full rounded-xl border px-3 py-2.5 text-left transition {on ? 'border-brass-400/60 bg-brass-400/[0.06]' : 'border-ink-700 bg-ink-850 hover:border-ink-500'}"
              onclick={() => {
                selectedTask = t.instanceId;
                selectedRun = null;
              }}
            >
              <div class="flex items-center gap-2">
                <span class="truncate text-[13px] font-semibold">{t.label}</span>
                <span class="ml-auto shrink-0 font-mono text-[10.5px] text-mist-400">{ago(t.since)}</span>
              </div>
              <div class="mt-1 flex items-center gap-1.5 text-[11.5px] text-mist-400">
                <span class="rounded-full bg-iris-400/15 px-1.5 text-iris-300">{t.assignee ?? 'Unassigned'}</span>
                <span class="truncate">{t.processName}</span>
                <span class="ml-auto font-mono text-[10.5px]">#{t.instanceId.slice(-5)}</span>
              </div>
            </button>
          </li>
        {:else}
          <li class="mt-6 px-4 text-center text-[12.5px] leading-relaxed text-mist-400">
            <div class="mx-auto mb-3 grid size-12 place-items-center rounded-2xl border border-dashed border-ink-600"><Icon name="check" size={20} /></div>
            Inbox zero. {latest ? 'Start a run to create work.' : 'Publish this process, then start a run.'}
          </li>
        {/each}
      </ul>
    </section>

    <!-- Detail -->
    <section class="min-h-0 overflow-y-auto bg-ink-900" aria-label="Details">
      {#if task}
        {#key task.instanceId + task.nodeId}
          <div class="rise mx-auto max-w-xl p-6">
            <div class="mb-1 flex items-center gap-2 text-[11px] font-semibold tracking-[0.12em] text-iris-300 uppercase">
              <Icon name="user" size={13} /> Task for {task.assignee ?? 'anyone'}
            </div>
            <h2 class="text-2xl font-semibold tracking-tight">{task.label}</h2>
            <p class="mt-1 text-[13px] text-mist-400">{task.processName} · run <span class="font-mono">#{task.instanceId.slice(-5)}</span></p>

            {#if Object.keys(task.vars).length}
              <div class="mt-5 grid grid-cols-2 gap-2">
                {#each Object.entries(task.vars) as [k, v] (k)}
                  <div class="rounded-xl border border-ink-700 bg-ink-850 px-3 py-2 {typeof v === 'string' && v.length > 26 ? 'col-span-2' : ''}">
                    <div class="text-[10.5px] tracking-wider text-mist-400 uppercase">{k.replace(/_/g, ' ')}</div>
                    <div class="line-clamp-2 text-[14px] font-medium">{typeof v === 'boolean' ? (v ? 'Yes' : 'No') : String(v ?? '—')}</div>
                  </div>
                {/each}
              </div>
            {/if}

            <div class="mt-6 rounded-2xl border border-ink-700 bg-ink-850 p-5">
              <FormView fields={task.fields} submitLabel="Complete task" {busy} onsubmit={complete} onsample />
            </div>
          </div>
        {/key}
      {:else if run}
        <div class="rise mx-auto max-w-xl p-6">
          <div class="mb-1 flex items-center gap-2 text-[11px] font-semibold tracking-[0.12em] text-mist-400 uppercase">
            <span class="size-2 rounded-full {DOT[run.status]}"></span> Run {run.status}
          </div>
          <h2 class="text-2xl font-semibold tracking-tight">{run.processName} <span class="font-mono text-base text-mist-400">#{run.id.slice(-5)}</span></h2>
          <p class="mt-1 text-[13px] text-mist-400">Version v{run.processVersion} · started {ago(run.createdAt)} ago</p>
          {#if run.error}<p class="mt-3 rounded-xl border border-coral-400/40 bg-coral-400/5 px-3 py-2 text-[13px] text-coral-400">{run.error}</p>{/if}
          <ol class="relative mt-6 ml-2 border-l border-ink-600 pl-6">
            {#each run.history as h, i (i)}
              <li class="relative pb-5">
                <span class="absolute top-0.5 -left-[31px] grid size-4 place-items-center rounded-full border border-ink-600 bg-ink-850">
                  <span class="size-1.5 rounded-full {h.kind === 'end' ? 'bg-tide-400' : h.kind === 'task' ? 'bg-iris-400' : h.kind === 'decision' ? 'bg-brass-400' : 'bg-orchid-400'}"></span>
                </span>
                <div class="flex items-baseline gap-2">
                  <span class="text-[14px] font-medium">{h.label}</span>
                  <span class="text-[11px] text-mist-400 capitalize">{h.kind}</span>
                  <span class="ml-auto font-mono text-[11px] text-mist-400">{new Date(h.at).toLocaleTimeString()}</span>
                </div>
                {#if h.note}<p class="mt-0.5 font-mono text-[11.5px] break-words text-mist-400">{h.note}</p>{/if}
              </li>
            {/each}
          </ol>
        </div>
      {:else}
        <div class="grid h-full place-items-center p-8 text-center">
          <div class="max-w-sm">
            <div class="mx-auto mb-4 grid size-14 place-items-center rounded-2xl bg-ink-800 text-mist-300"><Icon name="run" size={24} /></div>
            <h2 class="text-lg font-semibold">Run it for real</h2>
            <p class="mt-1 text-[13px] leading-relaxed text-mist-400">
              Publishing freezes a version of the canvas. Each run follows that version, pausing in the inbox whenever a person needs to act.
              {#if runtime.kind === 'local'}Runs are stored in this browser; start the server to share an inbox with your team.{/if}
            </p>
          </div>
        </div>
      {/if}
    </section>

    <!-- Runs -->
    <section class="flex min-h-0 flex-col bg-ink-900" aria-label="Runs">
      <header class="px-4 pt-4 pb-2">
        <div class="flex items-center gap-2">
          <Icon name="run" class="text-tide-300" />
          <h2 class="text-[13px] font-semibold">Runs</h2>
        </div>
        <div class="mt-3 grid grid-cols-3 gap-1.5 text-center">
          {#each [['Waiting', stats.open, 'text-brass-300'], ['Done', stats.done, 'text-tide-300'], ['Failed', stats.failed, 'text-coral-400']] as [k, v, c] (k)}
            <div class="rounded-lg border border-ink-700 bg-ink-850 py-1.5">
              <div class="text-base font-semibold tabular-nums {c}">{v}</div>
              <div class="text-[10px] tracking-wider text-mist-400 uppercase">{k}</div>
            </div>
          {/each}
        </div>
      </header>
      <ul class="flex flex-1 flex-col gap-1 overflow-y-auto px-3 pb-3">
        {#each runs as r (r.id)}
          {@const on = r.id === (selectedRun ?? selectedTask)}
          <li>
            <button
              class="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left transition {on ? 'bg-ink-700' : 'hover:bg-ink-800'}"
              onclick={() => {
                selectedRun = r.id;
                selectedTask = r.status === 'waiting' ? r.id : null;
              }}
            >
              <span class="size-2 shrink-0 rounded-full {DOT[r.status]} {r.status === 'waiting' ? 'pulse' : ''}"></span>
              <span class="min-w-0 flex-1">
                <span class="block truncate text-[12.5px]">{r.processName}</span>
                <span class="block truncate text-[11px] text-mist-400">
                  {r.status === 'completed' ? `ended at ${r.history.at(-1)?.label}` : r.status === 'waiting' ? `at ${defMap.get(`${r.processId}@${r.processVersion}`)?.nodes.find((n) => n.id === r.current)?.label ?? '…'}` : r.status}
                </span>
              </span>
              <span class="font-mono text-[10.5px] text-mist-400">{ago(r.createdAt)}</span>
            </button>
          </li>
        {:else}
          <li class="px-3 py-6 text-center text-[12px] text-mist-400">No runs yet.</li>
        {/each}
      </ul>
    </section>
  </div>
</div>
