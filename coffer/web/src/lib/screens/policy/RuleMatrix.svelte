<script lang="ts">
  import { onMount } from 'svelte';
  import { api, unwrap, ApiError, isAbort } from '../../api/client';
  import type { Label, LabelRule, LabelRules, ReachPreview, RulePatch } from '../../api/types';
  import { Resource } from '../../resource.svelte';
  import { session } from '../../session.svelte';
  import { toasts } from '../../toast.svelte';
  import { onKeys, isMod } from '../../keys';
  import { pushLayer } from '../../layers';
  import { Debounced } from '../../debounce';
  import { LABELS, labelName, num, plural, modKey } from '../../format';
  import LabelPill from '../../components/ui/LabelPill.svelte';
  import Switch from '../../components/ui/Switch.svelte';
  import Button from '../../components/ui/Button.svelte';
  import ErrorState from '../../components/ui/ErrorState.svelte';

  type Col = 'external_access' | 'agent_access' | 'share_links';
  const COLS: { key: Col; title: string; what: string; noun: [string, string] }[] = [
    { key: 'external_access', title: 'External guests', what: 'external guests', noun: ['guest', 'guests'] },
    { key: 'agent_access', title: 'AI agents', what: 'agents', noun: ['agent', 'agents'] },
    { key: 'share_links', title: 'Share links', what: 'share links', noun: ['principal', 'principals'] },
  ];

  const res = new Resource<LabelRules>();
  const load = () => res.load((signal) => unwrap(api.GET('/label-rules', { signal })));
  onMount(() => {
    void load();
  });

  const rules = $derived([...(res.data?.rules ?? [])].sort((a, b) => LABELS.indexOf(a.label) - LABELS.indexOf(b.label)));
  type Pending = { label: Label; col: Col; effect: 'allow' | 'block' };
  let pending = $state<Pending[]>([]);
  let preview = $state<ReachPreview | null>(null);
  let pvError = $state<ApiError | null>(null);
  let saving = $state(false);
  let saveError = $state<string | null>(null);
  let layer: (() => void) | null = null;

  const effectOf = (r: LabelRule, col: Col): 'allow' | 'block' => pending.find((p) => p.label === r.label && p.col === col)?.effect ?? r[col] ?? 'allow';
  const isPending = (label: Label, col: Col) => pending.some((p) => p.label === label && p.col === col);

  const runPreview = new Debounced(async (signal: AbortSignal, list: Pending[]) => {
    preview = null;
    pvError = null;
    try {
      preview = await unwrap(
        api.POST('/reach/preview', { body: { changes: list.map((p) => ({ op: 'label_rule' as const, label: p.label, [p.col]: p.effect })) }, signal }),
      );
    } catch (e) {
      if (!isAbort(e)) pvError = e instanceof ApiError ? e : null;
    }
  });

  function toggle(r: LabelRule, col: Col) {
    const orig = r[col] ?? 'allow';
    const next = effectOf(r, col) === 'allow' ? 'block' : 'allow';
    const rest = pending.filter((p) => !(p.label === r.label && p.col === col));
    pending = next === orig ? rest : [...rest, { label: r.label, col, effect: next }];
    saveError = null;
    if (pending.length) {
      if (!layer) layer = pushLayer(discard);
      runPreview.run($state.snapshot(pending));
    } else discard();
  }
  function discard() {
    pending = [];
    preview = null;
    pvError = null;
    saveError = null;
    runPreview.cancel();
    layer?.();
    layer = null;
  }

  async function save() {
    if (!pending.length || !preview || saving || reason) return;
    saving = true;
    saveError = null;
    const byLabel = new Map<Label, RulePatch>();
    for (const p of pending) {
      const patch = byLabel.get(p.label) ?? { label: p.label };
      patch[p.col] = p.effect;
      byLabel.set(p.label, patch);
    }
    try {
      const out = await unwrap(api.PATCH('/label-rules', { body: { rules: [...byLabel.values()], if_policy_version: preview.policy_version } }));
      res.set(out);
      const names = [...byLabel.keys()].map(labelName);
      toasts.show(names.length === 1 ? `Saved ${names[0]} rule` : `Saved ${names.join(' and ')} rules`);
      discard();
    } catch (e) {
      if (e instanceof ApiError && e.code === 'stale_policy') {
        saveError = `${e.detail}`;
        void load();
        runPreview.run($state.snapshot(pending));
      } else saveError = e instanceof ApiError ? e.detail : 'Saving failed.';
    } finally {
      saving = false;
    }
  }

  function sentence(p: Pending, i: number): string {
    const col = COLS.find((c) => c.key === p.col)!;
    let s = `${labelName(p.label)}: ${p.effect} ${col.what}.`;
    const pc = preview?.per_change.find((x) => x.index === i);
    if (pc) {
      const who = pc.principals_affected ? ` for ${plural(pc.principals_affected, col.noun[0], col.noun[1])}` : '';
      if (pc.files_lost) s += ` ${plural(pc.files_lost, 'file')} become unreachable${who}.`;
      if (pc.files_gained) s += ` ${plural(pc.files_gained, 'file')} become reachable${who}.`;
      if (!pc.files_lost && !pc.files_gained && p.col !== 'share_links') s += ' No files change reach.';
    }
    return s;
  }

  const reason = $derived(session.writeBlock ?? (session.isAdmin ? null : 'Only admins can change label rules'));
  const cellEls: Record<string, HTMLButtonElement | null> = $state({});
  let focusCell = $state('0:0');

  function cellKey(e: KeyboardEvent, ri: number, ci: number) {
    const d: Record<string, [number, number]> = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1] };
    const m = d[e.key];
    if (!m) return;
    e.preventDefault();
    const r = Math.max(0, Math.min(rules.length - 1, ri + m[0]));
    const c = Math.max(0, Math.min(COLS.length - 1, ci + m[1]));
    focusCell = `${r}:${c}`;
    cellEls[focusCell]?.focus();
  }

  onMount(() =>
    onKeys((e) => {
      if (isMod(e) && e.key.toLowerCase() === 's') {
        if (pending.length) void save();
        return true;
      }
      return false;
    }),
  );
</script>

<section class="flex flex-col rounded-lg border border-line bg-surface" aria-labelledby="rules-title">
  <header class="border-b border-line px-4 py-3">
    <h2 id="rules-title" class="font-display text-lg font-semibold text-ink">Label rules</h2>
    <p class="text-sm text-muted">A block overrides any grant. Changes are previewed and saved together.</p>
  </header>
  {#if res.status === 'error'}
    <ErrorState title="Couldn't load policy" error={res.error} onretry={load} />
  {:else if res.status !== 'ready'}
    <div class="flex flex-col gap-3 p-4" aria-hidden="true">
      {#each [1, 2, 3, 4] as i (i)}<div class="flex items-center gap-6"><span class="skeleton h-5 w-28 rounded-pill"></span>{#each [1, 2, 3] as j (j)}<span class="skeleton h-5 w-24 rounded-sm"></span>{/each}</div>{/each}
    </div>
    <span class="sr-only" role="status">Loading policy</span>
  {:else}
    <table role="grid" aria-label="Label rules" class="w-full border-collapse text-sm">
      <thead>
        <tr class="h-8 bg-sunken text-left text-xs text-muted">
          <th scope="col" class="px-4 font-semibold">Label</th>
          {#each COLS as c (c.key)}<th scope="col" class="px-4 font-semibold">{c.title}</th>{/each}
        </tr>
      </thead>
      <tbody>
        {#each rules as r, ri (r.label)}
          <tr class="h-12 border-t border-line">
            <th scope="row" class="px-4 text-left font-normal">
              <span class="flex items-center gap-2"><LabelPill label={r.label} /><span class="font-mono text-xs text-muted tabular">{num(r.file_count)} files</span></span>
            </th>
            {#each COLS as c, ci (c.key)}
              {@const eff = effectOf(r, c.key)}
              {@const k = `${ri}:${ci}`}
              <td class="px-3" role="gridcell">
                <Switch
                  bind:el={cellEls[k]}
                  checked={eff === 'allow'}
                  label="{labelName(r.label)}, {c.title}: {eff === 'allow' ? 'Allow' : 'Block'}"
                  pending={isPending(r.label, c.key)}
                  disabledReason={reason}
                  tabindex={k === focusCell ? 0 : -1}
                  onfocus={() => (focusCell = k)}
                  onkeydown={(e) => cellKey(e, ri, ci)}
                  ontoggle={() => toggle(r, c.key)}
                />
              </td>
            {/each}
          </tr>
        {/each}
      </tbody>
    </table>
    {#if reason}<p class="border-t border-line px-4 py-2 text-xs text-muted">{reason}.</p>{/if}
  {/if}
</section>

{#if pending.length}
  <div role="region" aria-label="Pending rule changes" aria-live="polite" class="fade-in fixed right-6 bottom-6 left-(--size-nav-rail) z-30 ml-6 flex items-start gap-4 rounded-lg border border-preview bg-raised px-4 py-3 shadow-pop">
    <span class="mt-1.5 size-2 shrink-0 rounded-pill bg-preview" aria-hidden="true"></span>
    <div class="min-w-0 flex-1">
      <p class="text-xs font-semibold text-muted">{plural(pending.length, 'pending change')}</p>
      <ul class="mt-1 flex flex-col gap-0.5 text-sm text-ink" data-testid="pending-list">
        {#each pending as p, i (`${p.label}.${p.col}`)}
          <li>{#if preview}{sentence(p, i)}{:else}<span>{labelName(p.label)}: {p.effect} {COLS.find((c) => c.key === p.col)?.what}.</span> <span class="text-muted">Computing impact</span>{/if}</li>
        {/each}
      </ul>
      {#if preview && (preview.links_newly_blocked || preview.links_newly_unblocked)}
        <p class="mt-1 text-sm text-muted">
          {#if preview.links_newly_blocked}{plural(preview.links_newly_blocked, 'share link')} become blocked.{/if}
          {#if preview.links_newly_unblocked} {plural(preview.links_newly_unblocked, 'share link')} become active.{/if}
        </p>
      {/if}
      {#if preview && pending.length > 1}
        <p class="mt-1 text-sm text-muted">Together: {plural(preview.files_lost.total, 'file')} lose reach, {plural(preview.files_gained.total, 'file')} gain reach, {plural(preview.principals_affected.total, 'principal')} affected.</p>
      {/if}
      {#if pvError}<p role="alert" class="mt-1 text-sm text-danger">{pvError.detail}</p>{/if}
      {#if saveError}<p role="alert" class="mt-1 text-sm text-danger">{saveError}</p>{/if}
    </div>
    <div class="flex shrink-0 gap-2">
      <Button onclick={discard} kbd="Esc">Discard</Button>
      <Button variant="primary" loading={saving} disabled={!preview} disabledReason={reason} onclick={save} kbd="{modKey} S">Save rule{pending.length > 1 ? 's' : ''}</Button>
    </div>
  </div>
{/if}
