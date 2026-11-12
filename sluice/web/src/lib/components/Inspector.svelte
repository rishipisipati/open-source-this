<script lang="ts">
  import { checkExpr } from '../expr';
  import { KIND_META, studio } from '../studio.svelte';
  import type { FieldType } from '../types';
  import Icon from './Icon.svelte';

  const p = $derived(studio.active);
  const node = $derived(studio.selectedNode);
  const edge = $derived(studio.selectedEdge);
  const nodeName = (id: string) => p.nodes.find((n) => n.id === id)?.label ?? '?';
  const branches = $derived(node?.kind === 'decision' ? p.edges.filter((e) => e.from === node.id) : []);
  const edgeFromDecision = $derived(edge ? p.nodes.find((n) => n.id === edge.from)?.kind === 'decision' : false);

  const TYPES: FieldType[] = ['text', 'number', 'boolean', 'select', 'textarea'];
  const cp = () => studio.checkpoint();
  const slug = (s: string) =>
    s
      .trim()
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, '_')
      .replace(/^_|_$/g, '') || 'field';

  function select(nodeId?: string, edgeId?: string) {
    if (nodeId) studio.selection = { type: 'node', id: nodeId };
    else if (edgeId) studio.selection = { type: 'edge', id: edgeId };
  }
</script>

<aside class="panel flex h-full w-full shrink-0 lg:w-[320px] flex-col overflow-y-auto border-l" aria-label="Inspector">
  {#if node}
    {@const meta = KIND_META[node.kind]}
    <header class="sticky top-0 z-10 flex items-center gap-2 border-b border-ink-700 bg-ink-850/95 px-4 py-3 backdrop-blur">
      <span class="text-[11px] font-semibold tracking-[0.12em] text-mist-400 uppercase">{meta.label}</span>
      <span class="font-mono text-[10px] text-ink-500">{node.id}</span>
      <button class="btn-ghost ml-auto !p-1 text-coral-400 hover:!text-coral-400" aria-label="Delete step" title="Delete (⌫)" onclick={() => studio.deleteSelection()}>
        <Icon name="trash" size={15} />
      </button>
    </header>
    <div class="flex flex-col gap-4 p-4">
      <div>
        <label class="label" for="n-label">Name</label>
        <input id="n-label" class="field !text-[14px] font-semibold" bind:value={node.label} onfocus={cp} oninput={() => studio.touch()} />
      </div>

      {#if node.kind === 'task'}
        <div>
          <label class="label" for="n-assignee">Assigned role</label>
          <input id="n-assignee" class="field" placeholder="e.g. Manager" bind:value={node.assignee} onfocus={cp} />
        </div>
        <section>
          <div class="mb-2 flex items-center justify-between">
            <h3 class="label !mb-0">Form fields</h3>
            <button
              class="btn-ghost !py-0.5 text-xs text-tide-300"
              onclick={() => {
                cp();
                const n = (node.fields ??= []);
                n.push({ key: `field_${n.length + 1}`, label: `Field ${n.length + 1}`, type: 'text' });
              }}><Icon name="plus" size={13} /> Add</button
            >
          </div>
          <div class="flex flex-col gap-2">
            {#each node.fields ?? [] as f, i (i)}
              <div class="rise rounded-xl border border-ink-700 bg-ink-900/60 p-2.5">
                <div class="flex items-center gap-2">
                  <input
                    class="field !py-1"
                    aria-label="Field label"
                    bind:value={f.label}
                    onfocus={cp}
                    oninput={() => {
                      if (f.key.startsWith('field_')) f.key = slug(f.label);
                    }}
                  />
                  <button class="btn-ghost !p-1" aria-label="Remove field" onclick={() => (cp(), node.fields!.splice(i, 1))}><Icon name="x" size={14} /></button>
                </div>
                <div class="mt-2 grid grid-cols-[1fr_auto] gap-2">
                  <input class="field !py-1 font-mono !text-[12px]" aria-label="Variable key" bind:value={f.key} onfocus={cp} />
                  <select class="field !w-auto !py-1 !text-[12px]" aria-label="Field type" bind:value={f.type} onfocus={cp}>
                    {#each TYPES as t (t)}<option value={t}>{t}</option>{/each}
                  </select>
                </div>
                {#if f.type === 'select'}
                  <input
                    class="field mt-2 !py-1 !text-[12px]"
                    placeholder="Options, comma separated"
                    value={(f.options ?? []).join(', ')}
                    onfocus={cp}
                    onchange={(e) =>
                      (f.options = e.currentTarget.value
                        .split(',')
                        .map((s) => s.trim())
                        .filter(Boolean))}
                  />
                {/if}
                {#if f.type !== 'boolean'}
                  <label class="mt-2 flex items-center gap-2 text-[12px] text-mist-300">
                    <input type="checkbox" class="accent-tide-400" bind:checked={f.required} onfocus={cp} /> Required
                  </label>
                {/if}
              </div>
            {/each}
          </div>
        </section>
      {/if}

      {#if node.kind === 'automation'}
        <section>
          <div class="mb-2 flex items-center justify-between">
            <h3 class="label !mb-0">Set variables</h3>
            <button
              class="btn-ghost !py-0.5 text-xs text-tide-300"
              onclick={() => {
                cp();
                (node.assignments ??= []).push({ key: 'value', expr: '0' });
              }}><Icon name="plus" size={13} /> Add</button
            >
          </div>
          <div class="flex flex-col gap-2">
            {#each node.assignments ?? [] as a, i (i)}
              {@const err = a.expr.trim() ? checkExpr(a.expr) : 'Empty'}
              <div class="rounded-xl border bg-ink-900/60 p-2 {err ? 'border-coral-400/40' : 'border-ink-700'}">
                <div class="flex items-center gap-1.5 font-mono text-[12px]">
                  <input class="field !w-24 !py-1 !text-[12px] text-orchid-400" aria-label="Variable" bind:value={a.key} onfocus={cp} />
                  <span class="text-mist-400">=</span>
                  <button class="btn-ghost ml-auto !p-1" aria-label="Remove" onclick={() => (cp(), node.assignments!.splice(i, 1))}><Icon name="x" size={14} /></button>
                </div>
                <input class="field mt-1.5 !py-1 font-mono !text-[12px] {err ? 'invalid' : ''}" aria-label="Expression" bind:value={a.expr} onfocus={cp} spellcheck="false" />
                {#if err}<p class="mt-1 text-[11px] text-coral-400">{err}</p>{/if}
              </div>
            {/each}
          </div>
          <p class="mt-2 text-[11px] leading-relaxed text-mist-400">
            Expressions: <code class="font-mono text-mist-300">amount * 1.2</code>, <code class="font-mono text-mist-300">"Hi " + name</code>,
            <code class="font-mono text-mist-300">seats &gt;= 100 || sso</code>
          </p>
        </section>
      {/if}

      {#if node.kind === 'decision'}
        <section>
          <h3 class="label">Branches <span class="normal-case tracking-normal text-mist-400/80">(checked top to bottom)</span></h3>
          {#if branches.length === 0}
            <p class="rounded-lg border border-dashed border-ink-600 px-3 py-2 text-xs text-mist-400">Drag from this decision’s port to add branches.</p>
          {/if}
          <div class="flex flex-col gap-2">
            {#each branches as b (b.id)}
              {@const err = !b.isDefault && b.condition?.trim() ? checkExpr(b.condition) : null}
              <div class="rounded-xl border bg-ink-900/60 p-2.5 {err ? 'border-coral-400/40' : 'border-ink-700'}">
                <button class="flex w-full items-center gap-1.5 text-left text-[12px] text-mist-300 hover:text-mist-100" onclick={() => select(undefined, b.id)}>
                  <Icon name="chevron" size={13} /> to <span class="font-semibold text-mist-100">{nodeName(b.to)}</span>
                </button>
                {#if b.isDefault}
                  <p class="mt-1.5 rounded-lg bg-ink-800 px-2 py-1 text-[12px] text-mist-400">Otherwise (default)</p>
                {:else}
                  <input class="field mt-1.5 !py-1 font-mono !text-[12px] {err ? 'invalid' : ''}" placeholder="condition" bind:value={b.condition} onfocus={cp} spellcheck="false" />
                  {#if err}<p class="mt-1 text-[11px] text-coral-400">{err}</p>{/if}
                {/if}
                <label class="mt-2 flex items-center gap-2 text-[12px] text-mist-300">
                  <input type="radio" name="default-{node.id}" class="accent-tide-400" checked={!!b.isDefault} onchange={() => studio.setDefaultEdge(b.id)} /> Default branch
                </label>
              </div>
            {/each}
          </div>
        </section>
      {/if}

      <div>
        <label class="label" for="n-note">Notes</label>
        <textarea id="n-note" rows="2" class="field resize-none" placeholder="Context for whoever maintains this step" bind:value={node.note} onfocus={cp}></textarea>
      </div>
    </div>
  {:else if edge}
    <header class="flex items-center gap-2 border-b border-ink-700 px-4 py-3">
      <span class="text-[11px] font-semibold tracking-[0.12em] text-mist-400 uppercase">Connection</span>
      <button class="btn-ghost ml-auto !p-1 text-coral-400 hover:!text-coral-400" aria-label="Delete connection" onclick={() => studio.deleteSelection()}><Icon name="trash" size={15} /></button>
    </header>
    <div class="flex flex-col gap-4 p-4">
      <div class="flex items-center gap-2 text-[13px]">
        <button class="truncate rounded-lg bg-ink-800 px-2 py-1 hover:bg-ink-700" onclick={() => select(edge.from)}>{nodeName(edge.from)}</button>
        <Icon name="chevron" class="shrink-0 text-mist-400" />
        <button class="truncate rounded-lg bg-ink-800 px-2 py-1 hover:bg-ink-700" onclick={() => select(edge.to)}>{nodeName(edge.to)}</button>
      </div>
      <div>
        <label class="label" for="e-label">Label</label>
        <input id="e-label" class="field" placeholder="Shown on the canvas" bind:value={edge.label} onfocus={cp} />
      </div>
      {#if edgeFromDecision}
        {@const err = !edge.isDefault && edge.condition?.trim() ? checkExpr(edge.condition) : null}
        <div>
          <label class="label" for="e-cond">Take this branch when</label>
          <input id="e-cond" class="field font-mono {err ? 'invalid' : ''}" disabled={edge.isDefault} bind:value={edge.condition} onfocus={cp} spellcheck="false" />
          {#if err}<p class="mt-1 text-[11px] text-coral-400">{err}</p>{/if}
        </div>
        <label class="flex items-center gap-2 text-[13px] text-mist-300">
          <input type="checkbox" class="accent-tide-400" checked={!!edge.isDefault} onchange={(e) => (e.currentTarget.checked ? studio.setDefaultEdge(edge.id) : (cp(), (edge.isDefault = false)))} />
          Default branch (taken when nothing else matches)
        </label>
      {/if}
    </div>
  {:else}
    <header class="border-b border-ink-700 px-4 py-3">
      <span class="text-[11px] font-semibold tracking-[0.12em] text-mist-400 uppercase">Process</span>
    </header>
    <div class="flex flex-col gap-4 p-4">
      <div>
        <label class="label" for="p-name">Name</label>
        <input id="p-name" class="field !text-[14px] font-semibold" bind:value={p.name} onfocus={cp} />
      </div>
      <div>
        <label class="label" for="p-desc">Description</label>
        <textarea id="p-desc" rows="3" class="field resize-none" bind:value={p.description} onfocus={cp}></textarea>
      </div>
      <div class="grid grid-cols-3 gap-2 text-center">
        {#each [['Steps', p.nodes.length], ['Links', p.edges.length], ['Forms', p.nodes.filter((n) => n.kind === 'task').length]] as [k, val] (k)}
          <div class="rounded-xl border border-ink-700 bg-ink-900/60 py-2">
            <div class="text-lg font-semibold tabular-nums">{val}</div>
            <div class="text-[10px] tracking-wider text-mist-400 uppercase">{k}</div>
          </div>
        {/each}
      </div>
      <section>
        <h3 class="label">Validation</h3>
        {#if studio.issues.length === 0}
          <div class="flex items-center gap-2 rounded-xl border border-tide-400/25 bg-tide-400/5 px-3 py-2.5 text-[13px] text-tide-300">
            <Icon name="check" /> Every path ends cleanly.
          </div>
        {:else}
          <ul class="flex flex-col gap-1.5">
            {#each studio.issues as issue, i (i)}
              <li>
                <button
                  class="flex w-full items-start gap-2 rounded-lg border px-2.5 py-2 text-left text-[12.5px] leading-snug transition hover:bg-ink-800
                  {issue.level === 'error' ? 'border-coral-400/30 text-coral-400' : 'border-brass-400/25 text-brass-300'}"
                  onclick={() => select(issue.nodeId, issue.edgeId)}
                >
                  <Icon name="alert" size={14} class="mt-0.5 shrink-0" />
                  <span class="text-mist-100">{issue.message}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </section>
      <button class="btn mt-2 self-start text-coral-400" onclick={() => studio.removeProcess(p.id)}><Icon name="trash" size={14} /> Delete process</button>
    </div>
  {/if}
</aside>
