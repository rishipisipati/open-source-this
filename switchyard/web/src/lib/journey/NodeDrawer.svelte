<script lang="ts">
  // Step editor drawer. Every edit goes through the editor (undo step) and re-runs the simulation.
  import { untrack } from 'svelte';
  import type { Catalog, Guardrails, NodeType, RuleGroup, Segment, SimulationResult, Template, TemplatePreview } from '../api/types';
  import { api, reason, unwrap } from '../api/client';
  import Badge from '../components/Badge.svelte';
  import Button from '../components/Button.svelte';
  import Drawer from '../components/Drawer.svelte';
  import Input from '../components/Input.svelte';
  import Select from '../components/Select.svelte';
  import Spinner from '../components/Spinner.svelte';
  import { int, percent } from '../format';
  import type { Editor } from './editor.svelte';
  import { META, type GNode, type Unit, portLabel } from './graph';
  import RuleBuilder from './RuleBuilder.svelte';

  let {
    ed,
    nodeId,
    onclose,
    sim,
    issues,
    segments,
    templates,
    catalog,
    guardrails,
    previewProfileId,
  }: {
    ed: Editor;
    nodeId: string | null;
    onclose: () => void;
    sim: SimulationResult | null;
    issues: string[];
    segments: Segment[];
    templates: Template[];
    catalog: Catalog | null;
    guardrails: Guardrails | null;
    previewProfileId: number | null;
  } = $props();

  const node = $derived(nodeId ? (ed.graph.nodes.find((n) => n.id === nodeId) ?? null) : null);
  const stats = $derived(node ? sim?.nodes.find((n) => n.node_id === node.id) : undefined);
  const outs = $derived(node ? (sim?.edges ?? []).filter((e) => e.from === node.id) : []);
  const ro = $derived(ed.readOnly);

  function set(field: string, fn: (n: GNode) => void) {
    const id = nodeId;
    if (!id) return;
    ed.change((g) => {
      const n = g.nodes.find((x) => x.id === id);
      if (n) fn(n);
    }, `edit:${id}:${field}`);
  }
  const num = (v: string, d = 0) => (v.trim() === '' || Number.isNaN(Number(v)) ? d : Number(v));
  const val = (e: Event) => (e.currentTarget as HTMLInputElement | HTMLSelectElement).value;

  // ---- split rule: edited on a local copy, committed as one undo step per change ----
  let rule = $state<RuleGroup>({ combinator: 'and', conditions: [] });
  $effect(() => {
    void ed.external;
    const id = nodeId;
    untrack(() => {
      const n = id ? ed.node(id) : undefined;
      if (n?.type === 'split') rule = structuredClone($state.snapshot(n.config.rule) ?? { combinator: 'and', conditions: [] }) as RuleGroup;
    });
  });

  // ---- message preview, rendered by the API ----
  const template = $derived(node?.type === 'message' && node.config.template_id != null ? templates.find((t) => t.id === node.config.template_id) : undefined);
  let preview = $state<TemplatePreview | null>(null);
  let previewErr = $state<string | null>(null);
  let previewing = $state(false);
  $effect(() => {
    const t = template;
    const pid = previewProfileId;
    preview = null;
    previewErr = null;
    if (!t || pid == null) return;
    let live = true;
    previewing = true;
    unwrap(api.POST('/api/templates/preview', { body: { channel: t.channel, subject: t.subject, body: t.body, profile_id: pid } }))
      .then((p) => { if (live) preview = p; })
      .catch((e) => { if (live) previewErr = reason(e); })
      .finally(() => { if (live) previewing = false; });
    return () => { live = false; };
  });

  const UNITS = [{ value: 'minutes', label: 'minutes' }, { value: 'hours', label: 'hours' }, { value: 'days', label: 'days' }];
  const typeLabel = (t: NodeType) => META[t].label;
</script>

<Drawer open={node != null} title={node ? node.title : ''} width={400} {onclose}>
  {#snippet subtitle()}
    {#if node}<span class="text-xs uppercase tracking-[.07em] text-ink-2">{typeLabel(node.type)} step</span>{/if}
  {/snippet}
  {#if node}
    <div class="flex flex-col gap-4">
      {#if issues.length}
        <div role="alert" class="rounded-md border border-danger/40 bg-danger-soft px-3 py-2 text-sm">
          {#each issues as i (i)}<p>{i}</p>{/each}
        </div>
      {/if}
      {#if ro}<p class="rounded-md bg-surface-2 px-3 py-2 text-xs text-ink-2">Read-only version. Go back to the draft to edit.</p>{/if}
      <Input label="Step name" value={node.title} disabled={ro} oninput={(e) => set('title', (n) => (n.title = val(e)))} />

      {#if node.type === 'entry'}
        <Select
          label="Segment"
          disabled={ro}
          value={node.config.segment_id != null ? String(node.config.segment_id) : ''}
          options={[{ value: '', label: 'Everyone' }, ...segments.map((s) => ({ value: String(s.id), label: `${s.name} (${int(s.profile_count)})` }))]}
          onchange={(e) => set('segment', (n) => (n.config.segment_id = val(e) ? Number(val(e)) : null))}
        />
        <Select
          label="Trigger event"
          disabled={ro}
          value={node.config.trigger_event ?? ''}
          options={[{ value: '', label: 'None (segment membership)' }, ...(catalog?.events ?? []).map((e) => ({ value: e, label: e }))]}
          onchange={(e) => set('trigger', (n) => (n.config.trigger_event = val(e) || null))}
        />
        <Select
          label="Re-entry"
          disabled={ro}
          value={node.config.re_entry ?? 'never'}
          options={[{ value: 'never', label: 'Never re-enter' }, { value: 'after_exit', label: 'Can re-enter after exit' }]}
          onchange={(e) => set('reentry', (n) => (n.config.re_entry = val(e) as 'never' | 'after_exit'))}
        />
      {:else if node.type === 'message'}
        <Select
          label="Template"
          disabled={ro}
          value={node.config.template_id != null ? String(node.config.template_id) : ''}
          options={[...(node.config.template_id == null ? [{ value: '', label: 'Choose a template' }] : []), ...templates.map((t) => ({ value: String(t.id), label: `${t.name} (${t.channel})` }))]}
          onchange={(e) => set('template', (n) => (n.config.template_id = val(e) ? Number(val(e)) : null))}
        />
        {#if template}
          <div class="flex items-center gap-2"><Badge tone="accent">{template.channel}</Badge>
            {#if guardrails}
              <span class="text-xs text-ink-2">
                {guardrails.frequency_cap.enabled ? `Cap ${guardrails.frequency_cap.max_messages} / ${guardrails.frequency_cap.window_hours} h` : 'No cap'},
                {guardrails.quiet_hours.enabled && guardrails.quiet_hours.channels.includes(template.channel) ? `quiet ${guardrails.quiet_hours.start} to ${guardrails.quiet_hours.end} profile time` : 'no quiet hours'}
              </span>
            {/if}
          </div>
          <section class="rounded-md border border-line bg-surface-2 p-3" aria-label="Preview" aria-busy={previewing ? 'true' : undefined}>
            {#if previewing}<p class="flex items-center gap-2 text-ink-2"><Spinner /> Rendering...</p>
            {:else if previewErr}<p class="text-danger-ink">Preview failed: {previewErr}</p>
            {:else if preview && !preview.ok}
              {#each preview.errors as er, i (i)}<p class="text-danger-ink">Preview failed: {er.message} ({er.field} line <span class="num">{er.line}</span>).</p>{/each}
            {:else if preview}
              {#if preview.subject}<p class="font-semibold">{preview.subject}</p>{/if}
              <p class="whitespace-pre-wrap text-ink-2">{preview.body}</p>
            {/if}
          </section>
        {/if}
      {:else if node.type === 'delay'}
        <div class="grid grid-cols-2 gap-2">
          <Input label="Amount" numeric type="number" min="1" disabled={ro} value={String(node.config.amount ?? 1)} oninput={(e) => set('amount', (n) => (n.config.amount = num(val(e), 1)))} />
          <Select label="Unit" disabled={ro} value={node.config.unit ?? 'days'} options={UNITS} onchange={(e) => set('unit', (n) => (n.config.unit = val(e) as Unit))} />
        </div>
      {:else if node.type === 'split'}
        <p class="text-xs text-ink-2">Profiles matching the rule take <b>yes</b>, the rest take <b>no</b>.</p>
        {#key `${node.id}:${ed.external}`}
          <RuleBuilder idPrefix="split" bind:rules={rule} {catalog} disabled={ro} onchange={() => set('rule', (n) => (n.config.rule = structuredClone($state.snapshot(rule)) as RuleGroup))} />
        {/key}
      {:else if node.type === 'wait'}
        <Select label="Event" disabled={ro} value={node.config.event ?? ''} options={(catalog?.events ?? [node.config.event ?? '']).map((e) => ({ value: e, label: e }))} onchange={(e) => set('event', (n) => (n.config.event = val(e)))} />
        <div class="grid grid-cols-2 gap-2">
          <Input label="Timeout" numeric type="number" min="1" disabled={ro} value={String(node.config.timeout?.amount ?? 1)} oninput={(e) => set('tamount', (n) => (n.config.timeout = { amount: num(val(e), 1), unit: n.config.timeout?.unit ?? 'hours' }))} />
          <Select label="Timeout unit" disabled={ro} value={node.config.timeout?.unit ?? 'hours'} options={UNITS} onchange={(e) => set('tunit', (n) => (n.config.timeout = { amount: n.config.timeout?.amount ?? 1, unit: val(e) as Unit }))} />
        </div>
        <div class="grid grid-cols-2 gap-2">
          <Input label="Event branch name" disabled={ro} value={node.config.event_label ?? ''} oninput={(e) => set('elabel', (n) => (n.config.event_label = val(e)))} />
          <Input label="Timeout branch name" disabled={ro} value={node.config.timeout_label ?? ''} oninput={(e) => set('tlabel', (n) => (n.config.timeout_label = val(e)))} />
        </div>
      {:else if node.type === 'holdout'}
        <div class="grid grid-cols-2 gap-2">
          <Input label="Held out" unit="%" numeric type="number" min="1" max="50" disabled={ro} value={String(node.config.percent ?? 10)} oninput={(e) => set('percent', (n) => (n.config.percent = num(val(e), 10)))} helper="1 to 50" />
          <Input label="Seed" numeric type="number" disabled={ro} value={String(node.config.seed ?? 0)} oninput={(e) => set('seed', (n) => (n.config.seed = num(val(e), 0)))} />
        </div>
      {:else if node.type === 'exit'}
        <Input label="Reason label" disabled={ro} value={node.config.reason ?? ''} oninput={(e) => set('reason', (n) => (n.config.reason = val(e)))} />
      {/if}

      <section aria-label="Live counts for this step" class="border-t border-line pt-3">
        <h3 class="u-section-h mt-0">Live counts</h3>
        {#if stats}
          <dl class="grid grid-cols-2 gap-x-4 gap-y-1 text-sm">
            <dt class="text-ink-2">Entered</dt><dd class="num text-right">{int(stats.entered)}</dd>
            {#each outs as o (o.port)}
              <dt class="text-ink-2">{portLabel(node, o.port) || 'Next'}</dt><dd class="num text-right">{int(o.count)} <span class="text-ink-3">{percent(o.share)}</span></dd>
            {/each}
            {#if node.type === 'message'}
              <dt class="text-ink-2">Sent</dt><dd class="num text-right">{int(stats.sent)}</dd>
              <dt class="text-ink-2">Suppressed</dt><dd class="num text-right">{int(stats.suppressed)}</dd>
              <dt class="text-ink-2">Deferred (quiet hours)</dt><dd class="num text-right">{int(stats.deferred)}</dd>
            {/if}
            {#if stats.in_progress}<dt class="text-ink-2">Still here</dt><dd class="num text-right">{int(stats.in_progress)}</dd>{/if}
          </dl>
        {:else}
          <p class="text-xs text-ink-3">No simulation counts for this step yet.</p>
        {/if}
      </section>
    </div>
  {/if}
  {#snippet footer()}
    <Button variant="danger" disabled={ro} onclick={() => { ed.selection = node ? { kind: 'node', id: node.id } : null; ed.deleteSelection(); onclose(); }}>Delete step</Button>
    <span class="flex-1"></span>
    <Button onclick={onclose}>Done</Button>
  {/snippet}
</Drawer>
