<script lang="ts">
  import { newInstance, stepOnce } from '../engine';
  import { referencedVars } from '../expr';
  import { studio } from '../studio.svelte';
  import type { Instance, Vars } from '../types';
  import FormView from './FormView.svelte';
  import Icon from './Icon.svelte';

  const p = $derived(studio.active);
  let inst = $state<Instance | null>(null);
  let playing = $state(false);
  let pace = $state(770);
  const speed = $derived(1320 - pace);
  let initial = $state('{}');
  let initialErr = $state<string | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;

  /** Variables read by conditions/expressions but never set by a form or automation. */
  const inputs = $derived.by(() => {
    const produced = new Set<string>();
    for (const n of p.nodes) {
      n.fields?.forEach((f) => produced.add(f.key));
      n.assignments?.forEach((a) => produced.add(a.key));
    }
    const read = new Set<string>();
    for (const e of p.edges) if (e.condition) referencedVars(e.condition).forEach((v) => read.add(v));
    for (const n of p.nodes) n.assignments?.forEach((a) => referencedVars(a.expr).forEach((v) => read.add(v)));
    return [...read].filter((v) => !produced.has(v));
  });

  const waitingNode = $derived(inst?.status === 'waiting' ? p.nodes.find((n) => n.id === inst!.current) : undefined);

  function sync(i: Instance) {
    inst = i;
    studio.trail = [...i.history.map((h) => h.nodeId), ...(i.current ? [i.current] : [])];
    studio.trailEdges = i.history.map((h) => h.via).filter((x): x is string => !!x);
    studio.activeNode = i.current;
  }

  function parseInitial(): Vars | null {
    try {
      const v = JSON.parse(initial || '{}');
      if (typeof v !== 'object' || Array.isArray(v) || v === null) throw new Error('Must be a JSON object');
      initialErr = null;
      return v;
    } catch (e) {
      initialErr = (e as Error).message;
      return null;
    }
  }

  function reset() {
    stop();
    inst = null;
    studio.clearTrail();
  }
  function ensure(): Instance | null {
    if (inst && inst.status !== 'completed' && inst.status !== 'failed') return inst;
    const vars = parseInitial();
    if (!vars) return null;
    const i = newInstance(p, vars);
    sync(i);
    return i;
  }
  function step() {
    const cur = ensure();
    if (!cur || cur.status === 'waiting') return;
    sync(stepOnce(p, cur));
  }
  function play() {
    const cur = ensure();
    if (!cur) return;
    playing = true;
    tick();
  }
  function tick() {
    if (!playing || !inst) return;
    if (inst.status !== 'running') return stop();
    sync(stepOnce(p, inst));
    timer = setTimeout(tick, speed);
  }
  function stop() {
    playing = false;
    clearTimeout(timer);
  }
  function submitTask(data: Record<string, unknown>) {
    if (!inst) return;
    sync(stepOnce(p, inst, data));
    play();
  }

  // Reset when switching process or leaving simulate mode.
  $effect(() => {
    void studio.activeId;
    return () => reset();
  });

  const STATUS: Record<string, string> = {
    running: 'text-tide-300 bg-tide-400/10 border-tide-400/30',
    waiting: 'text-brass-300 bg-brass-400/10 border-brass-400/30',
    completed: 'text-tide-300 bg-tide-400/10 border-tide-400/30',
    failed: 'text-coral-400 bg-coral-400/10 border-coral-400/30'
  };
</script>

<aside class="panel flex h-full w-full shrink-0 lg:w-[320px] flex-col overflow-y-auto border-l" aria-label="Simulator">
  <header class="sticky top-0 z-10 border-b border-ink-700 bg-ink-850/95 px-4 py-3 backdrop-blur">
    <div class="flex items-center gap-2">
      <span class="text-[11px] font-semibold tracking-[0.12em] text-brass-300 uppercase">Simulator</span>
      {#if inst}
        <span class="ml-auto rounded-full border px-2 py-px text-[11px] capitalize {STATUS[inst.status]}">{inst.status}</span>
      {/if}
    </div>
    <div class="mt-3 flex items-center gap-1.5">
      {#if playing}
        <button class="btn-primary flex-1 !bg-brass-400 !border-brass-400/60 hover:!bg-brass-300" onclick={stop}>Pause</button>
      {:else}
        <button class="btn-primary flex-1 !bg-brass-400 !border-brass-400/60 hover:!bg-brass-300 !shadow-[0_8px_24px_-8px_rgba(245,184,75,.6)]" onclick={play} disabled={inst?.status === 'waiting'}>
          <Icon name="play" size={14} />
          {inst && inst.status !== 'completed' && inst.status !== 'failed' ? 'Continue' : 'Run'}
        </button>
      {/if}
      <button class="btn" onclick={step} disabled={playing || inst?.status === 'waiting'} title="Step one node"><Icon name="step" size={15} /> Step</button>
      <button class="btn !px-2" onclick={reset} aria-label="Reset simulation" title="Reset"><Icon name="reset" size={15} /></button>
    </div>
    <div class="mt-2.5 flex items-center gap-2 text-[11px] text-mist-400">
      <span>Slow</span>
      <input type="range" min="120" max="1200" step="20" class="flex-1 accent-brass-400" bind:value={pace} aria-label="Simulation speed" />
      <span>Fast</span>
    </div>
  </header>

  <div class="flex flex-col gap-4 p-4">
    {#if !inst}
      <section class="rise">
        <h3 class="label">Starting data</h3>
        <textarea class="field resize-none font-mono !text-[12px] {initialErr ? 'invalid' : ''}" rows="3" bind:value={initial} spellcheck="false"></textarea>
        {#if initialErr}<p class="mt-1 text-[11px] text-coral-400">{initialErr}</p>{/if}
        {#if inputs.length}
          <p class="mt-1.5 text-[11px] text-mist-400">Read but never set in this process: {#each inputs as v, i (v)}<code class="font-mono text-brass-300">{v}</code>{i < inputs.length - 1 ? ', ' : ''}{/each}</p>
        {/if}
      </section>
      <div class="rounded-xl border border-dashed border-ink-600 p-4 text-center text-[12.5px] leading-relaxed text-mist-400">
        Press <span class="text-brass-300">Run</span> to send a token through the process. It pauses at every human task so you can fill in the form — no deploy, no server.
      </div>
    {/if}

    {#if waitingNode}
      <section class="rise rounded-2xl border border-brass-400/40 bg-brass-400/[0.04] p-3.5">
        <div class="mb-3 flex items-center gap-2">
          <span class="grid size-6 place-items-center rounded-md bg-iris-400/15 text-iris-300"><Icon name="user" size={13} /></span>
          <div class="min-w-0">
            <div class="truncate text-[13px] font-semibold">{waitingNode.label}</div>
            <div class="text-[11px] text-mist-400">Waiting for {waitingNode.assignee ?? 'someone'}</div>
          </div>
        </div>
        {#key inst?.history.length}
          <FormView fields={waitingNode.fields ?? []} submitLabel="Submit" onsubmit={submitTask} onsample />
        {/key}
      </section>
    {/if}

    {#if inst?.status === 'failed'}
      <div class="rise flex gap-2 rounded-xl border border-coral-400/40 bg-coral-400/5 p-3 text-[12.5px] text-coral-400">
        <Icon name="alert" class="mt-0.5 shrink-0" />
        <span>{inst.error}</span>
      </div>
    {/if}
    {#if inst?.status === 'completed'}
      {@const end = inst.history.at(-1)}
      <div class="rise flex items-center gap-2 rounded-xl border border-tide-400/30 bg-tide-400/5 p-3 text-[13px] text-tide-300">
        <Icon name="flag" /> Finished at <span class="font-semibold">“{end?.label}”</span> in {inst.history.length} steps
      </div>
    {/if}

    {#if inst}
      <section>
        <h3 class="label">Variables</h3>
        {#if Object.keys(inst.vars).length === 0}
          <p class="text-[12px] text-mist-400">None yet.</p>
        {:else}
          <dl class="overflow-hidden rounded-xl border border-ink-700 font-mono text-[12px]">
            {#each Object.entries(inst.vars) as [k, val] (k)}
              <div class="flex gap-3 border-b border-ink-700/70 px-3 py-1.5 last:border-0 odd:bg-ink-900/40">
                <dt class="w-28 shrink-0 truncate text-mist-400">{k}</dt>
                <dd class="min-w-0 truncate {typeof val === 'number' ? 'text-brass-300' : typeof val === 'boolean' ? 'text-orchid-400' : 'text-tide-300'}">{JSON.stringify(val)}</dd>
              </div>
            {/each}
          </dl>
        {/if}
      </section>

      <section>
        <h3 class="label">Trace</h3>
        <ol class="relative ml-1.5 border-l border-ink-600 pl-4">
          {#each inst.history as h, i (i)}
            <li class="rise relative pb-3 last:pb-0">
              <span class="absolute top-1 -left-[21px] size-2.5 rounded-full border-2 border-ink-850 bg-brass-400"></span>
              <div class="text-[12.5px] font-medium">{h.label}</div>
              {#if h.note}<div class="font-mono text-[11px] break-words text-mist-400">{h.note}</div>{/if}
            </li>
          {/each}
          {#if inst.current}
            <li class="relative">
              <span class="pulse absolute top-1 -left-[21px] size-2.5 rounded-full border-2 border-ink-850 bg-brass-300"></span>
              <div class="text-[12.5px] text-brass-300">{p.nodes.find((n) => n.id === inst!.current)?.label} …</div>
            </li>
          {/if}
        </ol>
      </section>
    {/if}
  </div>
</aside>
