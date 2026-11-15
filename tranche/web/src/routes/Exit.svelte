<script lang="ts">
  /**
   * Exit waterfall (flows F12, components.md Signature B). The client engine recomputes during
   * slider drags; when the slider settles the server's authoritative waterfall is fetched and,
   * if it answers the same question, it replaces the client numbers.
   */
  import { onDestroy } from 'svelte';
  import Receipt from '@lucide/svelte/icons/receipt-text';
  import Info from '@lucide/svelte/icons/info';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Button from '../lib/components/Button.svelte';
  import NumberInput from '../lib/components/NumberInput.svelte';
  import Slider from '../lib/components/Slider.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Select from '../lib/components/Select.svelte';
  import Num from '../lib/components/Num.svelte';
  import Swatch from '../lib/components/Swatch.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorCard from '../lib/components/ErrorCard.svelte';
  import PageHeader from '../lib/components/PageHeader.svelte';
  import OwnershipBar from '../lib/charts/OwnershipBar.svelte';
  import WaterfallChart, { type WSeries, type WBreakpoint } from '../lib/charts/WaterfallChart.svelte';
  import type { Segment, SeriesColor } from '../lib/charts/series';
  import { resource } from '../lib/stores/resource.svelte';
  import { getCap, getClasses, getGrants, getSafes, getScenarios, keys } from '../lib/data';
  import { api, unwrap, type Schemas } from '../lib/api/client';
  import { session, seriesKey } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { announcer } from '../lib/stores/ui.svelte';
  import { shortcuts } from '../lib/stores/shortcuts.svelte';
  import { commands } from '../lib/stores/commands.svelte';
  import { explain, traceFromSteps } from '../lib/stores/explain.svelte';
  import { router, cpath } from '../lib/router.svelte';
  import { waterfallModel, rerunScenario, safesAsOf, holderGroupLabel, paletteIndex, type OptionsTreatment } from '../lib/model';
  import Banner from '../lib/components/Banner.svelte';
  import { breakpoints, computeWaterfall, explainBreakpoint, explainHolderPayout, takesLabel, totalPreference, type BreakpointPoint } from '../lib/engine/waterfall';
  import { waterfallResult } from '../lib/engine/toApi';
  import { Rational } from '../lib/engine/rational';
  import type { ExplainTrace } from '../lib/engine/types';
  import { fmtDate, fmtMoney, fmtMoneyCompact, fmtMultiple, fmtPct, fmtPrice, fmtShares, lrPercents, todayISO, canonicalDecimal } from '../lib/format';

  type Waterfall = Schemas['Waterfall'];
  type GroupBy = 'class' | 'stakeholder' | 'type';

  const cid = $derived(router.route.params.cid as string);
  const today = todayISO();
  const scenarioParam = $derived(router.query.get('scenario'));
  const options = $derived<OptionsTreatment>((['all_outstanding', 'vested_only', 'exclude'] as const).find((o) => o === router.query.get('options')) ?? 'all_outstanding');
  const groupBy = $derived<GroupBy>((['class', 'stakeholder', 'type'] as const).find((g) => g === router.query.get('group')) ?? 'class');

  const cap = resource(() => keys.cap(cid, today), () => getCap(cid));
  const classes = resource(() => keys.classes(cid), () => getClasses(cid));
  const grants = resource(() => keys.grants(cid, '', 'outstanding'), () => getGrants(cid, { status: 'outstanding' }));
  const safes = resource(() => keys.safes(cid, 'outstanding'), () => getSafes(cid, 'outstanding'));
  const scenarios = resource(() => keys.scenarios(cid), () => getScenarios(cid));
  const scenario = resource(
    () => (scenarioParam ? `scenario:${cid}:${scenarioParam}` : null),
    async () => ({ s: await unwrap(api.GET('/companies/{companyId}/scenarios/{scenarioId}', { params: { path: { companyId: cid, scenarioId: scenarioParam as string } } })), etag: '' }),
  );

  // Scenario base deleted / not found → fall back to the current cap table (flows F12).
  let fellBack = $state(false);
  $effect(() => {
    if (scenarioParam && scenario.error?.status === 404) {
      fellBack = true;
      router.setQuery({ scenario: null }, { replace: true });
    }
  });

  /* ---------------------------------------------------------------- inputs */
  let exitValue = $state(router.query.get('value') && /^\d+(\.\d{1,2})?$/.test(router.query.get('value') ?? '') ? (router.query.get('value') as string) : '');
  let expenses = $state(router.query.get('expenses') ?? '0');
  let exitParse = $state<'invalid' | 'empty' | 'fraction' | 'negative' | 'precision' | null>(null);
  let expParse = $state<'invalid' | 'empty' | 'fraction' | 'negative' | 'precision' | null>(null);

  const sc = $derived(scenarioParam && scenario.data ? scenario.data.s : null);
  // Scenario base (C-003 #1, matching the server): the current ledger projected at the scenario's
  // base date, with the round re-run from the scenario's saved inputs (never its saved outputs).
  const baseAsOf = $derived(sc?.baseAsOf ?? null);
  const capBase = resource(() => (baseAsOf ? keys.cap(cid, baseAsOf) : null), () => getCap(cid, baseAsOf));
  const safesAll = resource(() => (baseAsOf ? keys.safes(cid, 'all') : null), () => getSafes(cid, 'all'));
  const baseSafes = $derived(baseAsOf && safesAll.data ? safesAsOf(safesAll.data, baseAsOf) : null);
  const rerun = $derived(sc && capBase.data && baseSafes ? rerunScenario(sc, capBase.data, baseSafes) : null);
  const scenarioRound = $derived(rerun?.ok ? rerun.value : null);
  const rerunFailed = $derived(!!rerun && !rerun.ok);
  const ready = $derived(
    !!cap.data && !!classes.data && !!grants.data && !!safes.data && (!scenarioParam || !!scenario.error || (!!scenario.data && !!capBase.data && !!safesAll.data)),
  );
  const model = $derived.by(() => {
    if (!ready || !cap.data || !classes.data || !grants.data || !safes.data) return null;
    if (sc) {
      if (!capBase.data || !baseSafes || !scenarioRound) return null;
      return waterfallModel({ cap: capBase.data, classes: classes.data, grants: grants.data, safes: baseSafes, options, scenario: { scenario: sc, round: scenarioRound } });
    }
    return waterfallModel({ cap: cap.data, classes: classes.data, grants: grants.data, safes: safes.data, options });
  });
  const bps = $derived(model ? breakpoints(model) : []);
  const L = $derived(model ? totalPreference(model) : Rational.ZERO);

  // Stale scenario base (C-003 #1): the server's `basis.scenarioStale` is authoritative once it has
  // answered for this scenario; until then the scenario's own `stale` flag is the early signal.
  const listStale = $derived(!!sc && !!(scenarios.data ?? []).find((x) => x.id === sc.id)?.stale);
  const postMoney = $derived.by(() => {
    if (sc && scenarioRound) return Number(scenarioRound.postMoney);
    const c = cap.data;
    if (c?.lastPricedRound) return Number(c.lastPricedRound.pricePerShare) * c.totals.fullyDilutedShares;
    return 0;
  });
  const xMax = $derived(Math.max(10 * postMoney, 2 * L.toNumber(), 10_000_000));
  const niceMax = $derived.by(() => {
    const p = 10 ** Math.floor(Math.log10(xMax));
    return Math.ceil(xMax / p) * p;
  });

  // Default exit value: 1.5× post-money, rounded.
  $effect(() => {
    if (exitValue !== '' || !model) return;
    const guess = postMoney > 0 ? postMoney * 1.5 : Math.max(L.toNumber() * 2, 10_000_000);
    const p = 10 ** Math.floor(Math.log10(guess));
    exitValue = String(Math.round(guess / (p / 10)) * (p / 10));
  });

  const exitR = $derived(exitValue && !exitParse ? Rational.from(exitValue) : null);
  const expR = $derived(expenses && !expParse ? Rational.from(expenses) : Rational.ZERO);
  const expError = $derived(
    expParse ? 'Enter an amount of 0 or more.' : exitR && expR.gt(exitR) ? `Expenses can’t be larger than the exit value (${fmtMoney(exitR, { dp: 0 })}).` : null,
  );
  const exitError = $derived(exitParse ? 'Enter an amount like 45,000,000 or 45m.' : null);

  const basisMeta = $derived<Waterfall['basis']>(
    sc ? { kind: 'scenario', asOf: sc.baseAsOf, ledgerVersion: sc.baseLedgerVersion, scenarioId: sc.id, scenarioName: sc.name } : { kind: 'captable', asOf: today, ledgerVersion: cap.data?.ledgerVersion ?? 0 },
  );
  let lastGood: Waterfall | null = null;
  const client = $derived.by((): Waterfall | null => {
    if (!model || !exitR || expError) return lastGood;
    lastGood = waterfallResult(model, exitR, expR, { basis: basisMeta, options }, bps);
    return lastGood;
  });

  /* ---------------------------------------------------------------- server on settle */
  let server = $state<Waterfall | null>(null);
  let serverKey = $state('');
  let settleTimer: ReturnType<typeof setTimeout> | null = null;
  const paramKey = $derived(`${sc?.id ?? 'current'}|${exitR?.toFixed(2) ?? ''}|${expR.toFixed(2)}|${options}`);
  $effect(() => {
    const k = paramKey;
    if (!exitR || expError || !model) return;
    const ev = exitR.toFixed(2);
    const ex = expR.toFixed(2);
    const sid = sc?.id;
    if (settleTimer) clearTimeout(settleTimer);
    settleTimer = setTimeout(async () => {
      router.setQuery({ value: canonicalDecimal(Rational.from(ev), 2), expenses: ex === '0.00' ? null : ex }, { replace: true });
      try {
        const w = await unwrap(
          api.GET('/companies/{companyId}/waterfall', { params: { path: { companyId: cid }, query: { exitValue: ev, expenses: ex, options, ...(sid ? { scenarioId: sid } : {}) } } }),
        );
        // Only adopt an answer to the question we asked.
        if (k === paramKey && w.exitValue === ev && w.expenses === ex && w.optionsTreatment === options && (w.basis.scenarioId ?? null) === (sid ?? null)) {
          server = w;
          serverKey = k;
        }
      } catch {
        /* the client engine result stays on screen */
      }
    }, 450);
  });
  onDestroy(() => {
    if (settleTimer) clearTimeout(settleTimer);
    if (announceTimer) clearTimeout(announceTimer);
  });
  const wf = $derived(server && serverKey === paramKey ? server : client);
  const fromServer = $derived(!!server && serverKey === paramKey);
  const serverForScenario = $derived(!!sc && !!server && server.basis.scenarioId === sc.id ? server : null);
  const scenarioStale = $derived(!!sc && (serverForScenario ? serverForScenario.basis.scenarioStale === true : sc.stale || listStale));

  /* ---------------------------------------------------------------- series */
  const palette = $derived(session.palette);
  const groupOfHolder = $derived(new Map((cap.data?.stakeholders ?? []).map((s) => [s.stakeholderId, s.group as string])));
  interface G {
    key: string;
    label: string;
  }
  function holderGroup(key: string, kind: string, name: string): G {
    if (groupBy === 'type') {
      const l = holderGroupLabel(kind);
      return { key: l, label: l };
    }
    return { key, label: name };
  }
  // Exact payouts per group at a given net E.
  function groupPayouts(E: Rational): Map<string, { label: string; v: Rational }> {
    const out = new Map<string, { label: string; v: Rational }>();
    if (!model) return out;
    const w = computeWaterfall(model, E);
    if (groupBy === 'class') {
      for (const c of w.classes) out.set(c.key, { label: c.kind === 'option_pool' ? 'Options' : c.name, v: (out.get(c.key)?.v ?? Rational.ZERO).add(c.payout) });
    } else {
      for (const h of w.holders) {
        const g = holderGroup(h.key, h.info.kind, h.info.name);
        out.set(g.key, { label: g.label, v: (out.get(g.key)?.v ?? Rational.ZERO).add(h.exact) });
      }
    }
    return out;
  }
  const chart = $derived.by((): { series: WSeries[]; order: { key: string; label: string; color: SeriesColor }[] } => {
    if (!model) return { series: [], order: [] };
    const xs = [...bps.map((b) => b.E), Rational.from(Math.max(0, niceMax - expR.toNumber()))].filter((e, i, a) => a.findIndex((x) => x.eq(e)) === i).sort((a, b) => a.cmp(b));
    const samples = xs.map((E) => ({ x: E.toNumber() + expR.toNumber(), m: groupPayouts(E) }));
    const last = samples[samples.length - 1]?.m ?? new Map();
    let order = [...last.entries()].map(([key, g]) => ({ key, label: g.label, v: g.v })).sort((a, b) => b.v.cmp(a.v));
    let others: string[] = [];
    if (order.length > 8) {
      others = order.slice(7).map((o) => o.key);
      order = [...order.slice(0, 7), { key: '__others', label: `Others (${others.length})`, v: Rational.ZERO }];
    }
    const used = new Set<number>();
    const colorOf = (key: string, i: number): SeriesColor => {
      if (key === '__others') return null;
      if (groupBy === 'stakeholder') {
        const g = groupOfHolder.get(key);
        const idx = g ? paletteIndex(palette, seriesKey(g, key)) : null;
        if (idx !== null && !used.has(idx)) {
          used.add(idx);
          return idx;
        }
      }
      let k = i % 8;
      while (used.has(k) && used.size < 8) k = (k + 1) % 8;
      used.add(k);
      return k;
    };
    const ordered = order.map((o, i) => ({ key: o.key, label: o.label, color: colorOf(o.key, i) }));
    const series: WSeries[] = ordered.map((o) => ({
      key: o.key,
      label: o.label,
      color: o.color,
      points: [
        ...(expR.gt(0) ? [{ x: 0, y: 0 }] : []),
        ...samples.map((s) => ({
          x: s.x,
          y: o.key === '__others' ? others.reduce((a, k) => a + (s.m.get(k)?.v.toNumber() ?? 0), 0) : (s.m.get(o.key)?.v.toNumber() ?? 0),
        })),
      ],
    }));
    return { series, order: ordered };
  });
  const circled = ['①', '②', '③', '④', '⑤', '⑥', '⑦', '⑧', '⑨', '⑩'];
  const wbps = $derived<WBreakpoint[]>(
    bps
      .filter((b) => b.index > 0)
      .map((b) => ({ index: b.index, x: b.E.toNumber() + expR.toNumber(), short: fmtMoneyCompact(b.E.add(expR), { dp: 1 }), labels: b.labels, seriesKeys: b.classKeys })),
  );
  const cursor = $derived(exitR?.toNumber() ?? 0);

  /* ---------------------------------------------------------------- explain */
  const baseId = $derived(sc ? sc.id : `current@${today}`);
  const ctx = $derived(`${sc ? sc.name : `Current cap table as of ${fmtDate(today)}`} · ${options === 'all_outstanding' ? 'all options exercised' : options === 'vested_only' ? 'vested options only' : 'options excluded'}`);
  function holderBuilder(key: string, name: string): () => ExplainTrace | null {
    return () => {
      if (!model || !exitR) return null;
      const E = exitR.sub(expR);
      const w = computeWaterfall(model, E.lt(0) ? Rational.ZERO : E);
      const steps = explainHolderPayout(model, w, key, expR);
      const id = `holder_${key}_payout`;
      return traceFromSteps(steps, id, {
        title: `${name}, payout at ${fmtMoneyCompact(exitR)}`,
        context: ctx,
        explainId: `waterfall:${baseId}:${exitR.toFixed(2)}:${expR.toFixed(2)}:${options}:${id}`,
        conventions: [
          'Preferences are paid by seniority rank; each class takes the better of its preference or converting to common.',
          'Options pay exit value per share minus strike (net exercise).',
          'Cents are allocated by largest remainder so payouts sum exactly to net proceeds.',
        ],
      });
    };
  }
  function bpBuilder(bp: BreakpointPoint): () => ExplainTrace | null {
    return () => {
      if (!model) return null;
      const steps = explainBreakpoint(model, bp, expR);
      const last = steps[steps.length - 1];
      return last
        ? traceFromSteps(steps, last.id, { title: `Breakpoint ${circled[bp.index - 1] ?? bp.index}: ${bp.labels.join('; ')}`, context: ctx, explainId: `breakpoint:${baseId}:${options}:${bp.index}` })
        : null;
    };
  }
  $effect(() =>
    explain.register((id) => {
      const m = /^breakpoint:[^:]+(?::[^:]+)?:[a-z_]+:(\d+)$/.exec(id);
      if (m) {
        const bp = bps.find((b) => b.index === Number(m[1]));
        return bp ? bpBuilder(bp) : null;
      }
      const h = /:holder_(.+)_payout$/.exec(id);
      if (id.startsWith('waterfall:') && h && h[1]) {
        const hh = wf?.holders.find((x) => x.key === h[1]);
        return hh ? holderBuilder(hh.key, hh.name) : null;
      }
      return null;
    }),
  );
  function onBreakpoint(bp: WBreakpoint, el: Element) {
    const b = bps.find((x) => x.index === bp.index);
    if (b) explain.showLocal(`breakpoint:${baseId}:${options}:${b.index}`, bpBuilder(b), el as HTMLElement);
  }

  /* ---------------------------------------------------------------- table + summary */
  const holders = $derived([...(wf?.holders ?? [])].sort((a, b) => Rational.from(b.total).cmp(Rational.from(a.total))));
  const pctText = $derived(lrPercents(holders.map((h) => h.pctOfProceeds)));
  const pctOf = $derived(new Map(holders.map((h, i) => [h.key, pctText[i] ?? ''])));
  const colorByKey = $derived(new Map(chart.order.map((o) => [o.key, o.color])));
  const typeGroups = $derived.by(() => {
    const m = new Map<string, typeof holders>();
    for (const h of holders) {
      const l = holderGroupLabel(h.kind);
      m.set(l, [...(m.get(l) ?? []), h]);
    }
    return [...m.entries()].map(([label, hs]) => ({ label, hs, total: Rational.sum(hs.map((h) => h.total)), pref: Rational.sum(hs.map((h) => h.preference)), part: Rational.sum(hs.map((h) => h.participation)), shares: hs.reduce((a, h) => a + h.asConvertedShares, 0) }));
  });
  let expanded = $state<Record<string, boolean>>({});
  const net = $derived(wf ? Rational.from(wf.netProceeds) : Rational.ZERO);

  const summary = $derived.by((): Segment[] => {
    if (!wf || net.le(0)) return [];
    let pref = Rational.ZERO;
    let common = Rational.ZERO;
    let opts = Rational.ZERO;
    for (const h of wf.holders) {
      const optTotal = Rational.sum(h.lines.filter((l) => l.takes === 'options').map((l) => l.total));
      opts = opts.add(optTotal);
      pref = pref.add(h.preference);
      common = common.add(Rational.from(h.participation).sub(optTotal));
    }
    const parts = [
      { key: 'pref', label: 'Preferences', v: pref, color: 1 as SeriesColor },
      { key: 'common', label: 'Common & as-converted', v: common, color: 0 as SeriesColor },
      { key: 'opts', label: 'Options (net of strike)', v: opts, color: 3 as SeriesColor },
    ].filter((p) => p.v.gt(0));
    const pcts = lrPercents(parts.map((p) => p.v.div(net)));
    return parts.map((p, i) => ({ key: p.key, label: p.label, frac: p.v.div(net).toNumber(), color: p.color, valueText: pcts[i] ?? '', sub: fmtMoneyCompact(p.v) }));
  });

  const noPreferred = $derived(!!model && model.prefs.length === 0);
  const emptyCap = $derived(!!cap.data && cap.data.totals.fullyDilutedShares === 0);
  const unconverted = $derived(!!model && model.prefs.some((p) => p.classKind === 'safe'));

  // Settled announcement (flows F12 "Live behavior").
  let announceTimer: ReturnType<typeof setTimeout> | null = null;
  let first = true;
  $effect(() => {
    const w = wf;
    if (!w) return;
    if (first) {
      first = false;
      return;
    }
    if (announceTimer) clearTimeout(announceTimer);
    announceTimer = setTimeout(() => {
      const top = [...w.holders].sort((a, b) => Rational.from(b.total).cmp(Rational.from(a.total))).slice(0, 3);
      announcer.say(`At ${fmtMoney(w.exitValue, { dp: 0 })}: ${top.map((h) => `${h.name} receives ${fmtMoneyCompact(h.total)}`).join(', ')}.`);
    }, 500);
  });

  /* ---------------------------------------------------------------- chrome */
  let yMode = $state<'money' | 'pct'>('money');
  // Breakpoints cluster at the low end of the slider domain; a log axis spreads them out.
  let scale = $state<'linear' | 'log'>('log');
  let showBpTable = $state(false);
  const baseOptions = $derived([
    { value: '', label: `Current cap table (as of ${fmtDate(today)})` },
    ...(scenarios.data ?? []).map((s) => ({ value: s.id, label: `${s.name} — ${fmtMoneyCompact(s.postMoney)} post-money` })),
  ]);
  const quick = $derived(
    [
      ...(postMoney > 0 ? [{ label: '1× post-money', v: Math.round(postMoney) }] : []),
      ...(L.gt(0) ? [{ label: 'Total preferences', v: Math.round(L.add(expR).toNumber()) }] : []),
      ...bps.filter((b) => b.index > 0).slice(0, 3).map((b) => ({ label: `Breakpoint ${circled[b.index - 1]}`, v: Math.ceil(b.E.add(expR).toNumber()) })),
    ],
  );
  function setExit(v: number) {
    exitValue = String(Math.max(0, Math.round(v)));
    exitParse = null;
  }

  $effect(() =>
    page.set({
      crumbs: [{ label: session.company?.name ?? '' }, { label: 'Exit waterfall' }],
      title: 'Exit waterfall',
      status: fromServer ? { text: 'Server verified', tone: 'muted' } : null,
    }),
  );
  $effect(() =>
    shortcuts.register({
      v: () => router.setQuery({ group: groupBy === 'class' ? 'stakeholder' : groupBy === 'stakeholder' ? 'type' : null }),
    }),
  );
  $effect(() =>
    commands.registerPage([
      {
        id: 'exit:at',
        label: 'Model exit at…',
        group: 'This page',
        keywords: 'exit value',
        prompt: {
          placeholder: 'Exit value, like 45m',
          run: (raw) => {
            const m = /^\s*\$?([\d.,]+)\s*([kmb])?\s*$/i.exec(raw);
            if (!m || !m[1]) return 'Enter an amount like 45m.';
            const mult = { k: 1e3, m: 1e6, b: 1e9 }[(m[2] ?? '').toLowerCase() as 'k' | 'm' | 'b'] ?? 1;
            setExit(Number(m[1].replace(/,/g, '')) * mult);
            return null;
          },
        },
      },
      { id: 'exit:group', label: 'Cycle grouping (class / stakeholder / type)', group: 'This page', hint: 'V', run: () => router.setQuery({ group: groupBy === 'class' ? 'stakeholder' : groupBy === 'stakeholder' ? 'type' : null }) },
    ]),
  );
  const loadError = $derived(cap.error ?? classes.error ?? grants.error ?? safes.error ?? (scenario.error && scenario.error.status !== 404 ? scenario.error : null) ?? (sc ? (capBase.error ?? safesAll.error) : null));
</script>

<div class="mx-auto max-w-[1360px] space-y-3 px-6 py-5">
  <PageHeader title="Exit waterfall" overline="Liquidation · pro forma">
    {#snippet sub()}
      {#if wf}Who gets what at <span class="num text-text">{fmtMoney(wf.exitValue, { dp: 0 })}</span> · {sc ? sc.name : `cap table as of ${fmtDate(today)}`}{:else}Who gets paid, and in what order{/if}
    {/snippet}
    {#snippet actions()}
      {#if sc}<Button href={cpath(cid, `/rounds/${sc.id}`)}>Open scenario</Button>{/if}
    {/snippet}
  </PageHeader>

  {#if sc && scenarioStale}
    <Banner tone="warn" role="alert" class="text-sm">
      <p>This scenario’s base changed after it was saved — if its round is already in the ledger, those shares are counted twice. Open the scenario to review.</p>
      <p class="mt-1"><Button variant="link" size="sm" href={cpath(cid, `/rounds/${sc.id}`)}>Open scenario “{sc.name}”</Button></p>
    </Banner>
  {/if}
  {#if sc && rerunFailed}
    <Banner tone="danger" role="alert" class="text-sm">
      <p>This scenario’s round can’t be re-run on the current ledger as of {fmtDate(sc.baseAsOf)}, so its new shares aren’t modeled yet. <a class="font-semibold" href={cpath(cid, `/rounds/${sc.id}`)}>Open the scenario</a> to fix its inputs.</p>
    </Banner>
  {/if}

  {#if fellBack}
    <p role="status" class="banner banner-info text-sm">That scenario no longer exists. Showing the current cap table.</p>
  {/if}

  {#if loadError}
    <ErrorCard what="the exit waterfall" error={loadError} onretry={() => (cap.reload(), classes.reload(), grants.reload(), safes.reload(), scenario.reload(), capBase.reload(), safesAll.reload())} overviewHref={cpath(cid)} />
  {:else if emptyCap}
    <div class="panel">
      <EmptyState icon={Receipt} title="Nothing to distribute yet" body="The cap table is empty. Record share issuances in the ledger first.">
        {#snippet actions()}<Button variant="primary" href={cpath(cid, '/ledger')}>Go to ledger</Button>{/snippet}
      </EmptyState>
    </div>
  {:else}
    <!-- Controls -->
    <div role="toolbar" aria-label="Exit controls" class="panel controls grid lg:grid-cols-[1.6fr_1fr_1fr]">
      <section class="cell" aria-labelledby="c-exit">
        <div class="flex items-baseline justify-between gap-3">
          <h2 id="c-exit" class="caps-label">Exit value</h2>
          {#if wf}<span class="text-xs text-text-muted">net proceeds <span class="num text-text">{fmtMoney(wf.netProceeds, { dp: 0 })}</span></span>{/if}
        </div>
        {#if !ready}
          <Skeleton h="36px" class="mt-1" /><Skeleton h="10px" class="mt-3" />
        {:else}
          <div class="mt-1 flex items-start gap-3">
            <NumberInput id="exit-value" label="Exit value" labelHidden kind="money" bind:value={exitValue} bind:parseError={exitParse} error={exitError} class="w-[13rem] shrink-0" />
            <div class="min-w-0 flex-1 pt-1">
              <Slider
                label="Exit value"
                labelledby="c-exit"
                value={Math.max(100_000, exitR?.toNumber() ?? 0)}
                min={100_000}
                max={niceMax}
                scale="log"
                step={(v) => (v < 10_000_000 ? 100_000 : v < 100_000_000 ? 500_000 : 5_000_000)}
                format={(v) => fmtMoneyCompact(v, { dp: v >= 1e6 && v % 1e6 !== 0 ? 1 : 0 })}
                valuetext={(v) => `Exit value ${fmtMoney(Math.round(v), { dp: 0 })}`}
                oninput={setExit}
              />
            </div>
          </div>
          {#if quick.length}
            <div class="mt-2 flex flex-wrap gap-1.5" role="group" aria-label="Quick exit values">
              {#each quick as q (q.label)}
                <button type="button" class="chip" aria-pressed={exitR?.toNumber() === q.v} onclick={() => setExit(q.v)}>{q.label} <span class="num text-text-muted">{fmtMoneyCompact(q.v)}</span></button>
              {/each}
            </div>
          {/if}
        {/if}
      </section>
      <section class="cell space-y-3" aria-label="Base and expenses">
        <Select id="exit-base" label="Base" value={scenarioParam ?? ''} options={baseOptions} hint="Scenarios re-run their saved inputs on the current ledger." onchange={(e) => router.setQuery({ scenario: e.currentTarget.value || null })} />
        <NumberInput id="exit-expenses" label="Transaction expenses / debt" kind="money" bind:value={expenses} bind:parseError={expParse} error={expError} hint="Subtracted before preferences are paid." />
      </section>
      <section class="cell space-y-3" aria-label="Grouping and options">
        <div>
          <p class="field-label" id="grp-l">Group by</p>
          <Segmented label="Group by" value={groupBy} options={[{ value: 'class', label: 'Class' }, { value: 'stakeholder', label: 'Stakeholder' }, { value: 'type', label: 'Holder type' }]} onchange={(v) => router.setQuery({ group: v === 'class' ? null : v })} />
        </div>
        <div>
          <p class="field-label">Options</p>
          <Segmented
            label="Options treatment"
            value={options}
            options={[
              { value: 'all_outstanding', label: 'All exercised' },
              { value: 'vested_only', label: 'Vested only' },
              { value: 'exclude', label: 'Exclude' },
            ]}
            onchange={(v) => router.setQuery({ options: v === 'all_outstanding' ? null : v })}
          />
          <p class="field-hint mt-1">Options always pay net of strike.</p>
        </div>
      </section>
    </div>

    {#if noPreferred}
      <p role="note" class="banner banner-info text-sm">All shares are common, so proceeds split pro rata. Add preferred classes to see preferences at work.</p>
    {/if}

    <!-- Chart -->
    <section class="panel p-4" aria-labelledby="chart-h">
      <header class="flex flex-wrap items-center gap-3">
        <h2 id="chart-h" class="text-sm font-semibold">Payout by exit value</h2>
        <p class="text-xs text-text-muted">{groupBy === 'class' ? 'By class' : groupBy === 'stakeholder' ? 'By stakeholder' : 'By holder type'} · drag the line or use the slider</p>
        <span class="ml-auto flex gap-2">
          <Segmented compact label="Chart values" bind:value={yMode} options={[{ value: 'money', label: 'Payout $' }, { value: 'pct', label: 'Share of proceeds' }]} />
          <Segmented compact label="Exit value scale" bind:value={scale} options={[{ value: 'linear', label: 'Linear' }, { value: 'log', label: 'Log' }]} />
        </span>
      </header>
      <div class="mt-3 grid gap-4 xl:grid-cols-[minmax(0,1fr)_17rem]">
        <div class="min-w-0">
          {#if model && chart.series.length}
            <WaterfallChart
              series={chart.series}
              breakpoints={wbps}
              xMax={niceMax}
              {cursor}
              {yMode}
              {scale}
              label="Payout by exit value from $0 to {fmtMoneyCompact(niceMax)}, {chart.series.length} series, {wbps.length} breakpoints. Current exit value {fmtMoney(cursor, { dp: 0 })}."
              oncursor={setExit}
              onbreakpoint={onBreakpoint}
            />
            <ul class="mt-2 flex flex-wrap gap-x-4 gap-y-1 text-xs" aria-label="Legend">
              {#each chart.order as o (o.key)}<li class="flex items-center gap-1.5"><Swatch index={o.color} />{o.label}</li>{/each}
            </ul>
          {:else}
            <Skeleton h="300px" />
          {/if}
        </div>
        <div>
          <h3 class="caps-label">Breakpoints</h3>
          {#if !model}
            <div class="mt-2 space-y-2"><Skeleton h="14px" /><Skeleton h="14px" /></div>
          {:else if wbps.length === 0}
            <p class="mt-2 text-sm text-text-muted">No breakpoints: every share is common, so payouts grow in a straight line.</p>
          {:else}
            <ol class="mt-1.5 space-y-2">
              {#each bps.filter((b) => b.index > 0) as b (b.index)}
                <li class="bp flex gap-2 text-sm">
                  <span class="bp-mark" aria-hidden="true">{circled[b.index - 1]}</span>
                  <span class="min-w-0">
                    <Num value={fmtMoneyCompact(b.E.add(expR))} id="breakpoint:{baseId}:{options}:{b.index}" build={bpBuilder(b)} context="breakpoint {b.index}" class="font-semibold" />
                    <span class="block text-xs leading-snug text-text-muted">{b.labels.join('; ')}</span>
                  </span>
                </li>
              {/each}
            </ol>
            <button type="button" class="mt-2 text-xs font-semibold text-accent hover:underline" aria-expanded={showBpTable} onclick={() => (showBpTable = !showBpTable)}>{showBpTable ? 'Hide' : 'Show'} breakpoints as table</button>
          {/if}
        </div>
      </div>
      {#if showBpTable && model}
        <table class="tbl dense mt-3">
          <caption class="vh">Breakpoints and payouts</caption>
          <thead><tr><th scope="col">#</th><th scope="col">Exit value</th><th scope="col">What happens</th><th scope="col" class="r">Common value / share</th></tr></thead>
          <tbody>
            {#each bps.filter((b) => b.index > 0) as b (b.index)}
              <tr><td>{circled[b.index - 1]}</td><td class="num">{fmtMoney(b.E.add(expR), { dp: 0 })}</td><td>{b.labels.join('; ')}</td><td class="r">{fmtPrice(b.v)}</td></tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </section>

    <!-- Distribution summary -->
    {#if wf}
      <section class="panel p-4" aria-labelledby="dist-h">
        <h2 id="dist-h" class="text-sm font-semibold">Who gets the {fmtMoney(wf.netProceeds, { dp: 0 })}</h2>
        <div class="mt-3">
          {#if summary.length}
            <OwnershipBar segments={summary} label="Distribution of net proceeds: {summary.map((s) => `${s.label} ${s.valueText}`).join(', ')}" />
            <ul class="mt-2 flex flex-wrap gap-x-5 gap-y-1 text-xs">
              {#each summary as s (s.key)}<li class="flex items-center gap-1.5"><Swatch index={s.color} />{s.label} <span class="num text-text">{s.sub}</span> <span class="num text-text-muted">{s.valueText}</span></li>{/each}
            </ul>
          {:else}
            <p class="text-sm text-text-muted">Move the slider to see who gets paid.</p>
          {/if}
        </div>
      </section>
    {/if}

    <!-- Per-holder table -->
    <section class="panel overflow-x-auto" aria-labelledby="tbl-h">
      <header class="flex items-center gap-3 px-4 pt-3.5 pb-3">
        <h2 id="tbl-h" class="text-sm font-semibold">{groupBy === 'class' ? 'Payout by class' : 'Payout by holder'}</h2>
        {#if wf}<span class="text-xs text-text-muted">at {fmtMoney(wf.exitValue, { dp: 0 })}{wf.expenses !== '0.00' ? ` less ${fmtMoney(wf.expenses, { dp: 0 })} expenses` : ''} · common value per share <span class="num text-text">{fmtPrice(wf.commonValuePerShare)}</span></span>{/if}
      </header>
      {#if !wf}
        <div class="space-y-2 px-4 pb-4" aria-busy="true">{#each [0, 1, 2, 3, 4] as i (i)}<Skeleton h="16px" />{/each}</div>
      {:else if groupBy === 'class'}
        {@const cpct = lrPercents(wf.classes.map((c) => (net.gt(0) ? Rational.from(c.payout).div(net) : Rational.ZERO)))}
        <table class="tbl">
          <caption class="vh">Payout by class at {fmtMoney(wf.exitValue, { dp: 0 })}</caption>
          <thead>
            <tr><th scope="col">Class</th><th scope="col" class="r">Seniority</th><th scope="col" class="r">Shares (as-converted)</th><th scope="col">Takes</th><th scope="col" class="r">Preference</th><th scope="col" class="r">Total payout</th><th scope="col" class="r">% of proceeds</th><th scope="col" class="r">Converts above</th></tr>
          </thead>
          <tbody>
            {#each wf.classes as c, i (c.key)}
              <tr>
                <td><span class="flex items-center gap-2.5"><Swatch index={colorByKey.get(c.key) ?? null} /><span class="font-semibold">{c.kind === 'option_pool' ? `${c.name} (options)` : c.name}</span></span></td>
                <td class="r">{c.seniority ?? '—'}</td>
                <td class="r">{fmtShares(c.asConvertedShares)}</td>
                <td><span class="tag {c.takes === 'converts' ? 'tag-ok' : c.takes === 'preference' ? 'tag-trace' : ''}">{takesLabel(c.takes)}</span></td>
                <td class="r">{c.liquidationPreference !== '0.00' ? fmtMoney(c.liquidationPreference, { dp: 0 }) : '—'}</td>
                <td class="r font-semibold">{fmtMoney(c.payout)}</td>
                <td class="r">{cpct[i]}</td>
                <td class="r">{c.conversionThreshold ? fmtPrice(c.conversionThreshold) : '—'}</td>
              </tr>
            {/each}
          </tbody>
          <tfoot><tr><td>Total</td><td></td><td></td><td></td><td class="r">{fmtMoney(wf.totalPreference, { dp: 0 })}</td><td class="r">{fmtMoney(wf.netProceeds)}</td><td class="r">100.00%</td><td></td></tr></tfoot>
        </table>
      {:else}
        <table class="tbl">
          <caption class="vh">Payout by holder at {fmtMoney(wf.exitValue, { dp: 0 })}</caption>
          <thead>
            <tr>
              <th scope="col">Holder</th><th scope="col">Takes</th><th scope="col" class="r">Shares</th><th scope="col" class="r">Preference</th><th scope="col" class="r">Common / participation</th><th scope="col" class="r">Total payout</th><th scope="col" class="r">% of proceeds</th><th scope="col" class="r">Per share</th><th scope="col" class="r">Multiple</th>
            </tr>
          </thead>
          {#snippet holderRow(h: Waterfall['holders'][number], indent: boolean)}
            <tr>
              <td>
                <span class="flex items-center gap-2.5 {indent ? 'pl-6' : ''}">
                  {#if !indent}<Swatch index={colorByKey.get(h.key) ?? null} />{/if}
                  {#if h.stakeholderId}<a class="font-semibold no-underline hover:underline" href={cpath(cid, `/stakeholders/${h.stakeholderId}`)}>{h.name}</a>{:else}<span class="font-semibold">{h.name}</span><span class="tag tag-new">New</span>{/if}
                </span>
              </td>
              <td><span class="flex flex-wrap gap-1">{#each [...new Set(h.lines.map((l) => l.takes))] as t (t)}<span class="tag {t === 'converts' ? 'tag-ok' : t === 'preference' ? 'tag-trace' : ''}">{takesLabel(t)}</span>{/each}</span></td>
              <td class="r">{fmtShares(h.asConvertedShares)}</td>
              <td class="r">{h.preference !== '0.00' ? fmtMoney(h.preference, { dp: 0 }) : '—'}</td>
              <td class="r">{h.participation !== '0.00' ? fmtMoney(h.participation, { dp: 0 }) : '—'}</td>
              <td class="r"><Num value={fmtMoney(h.total)} id="waterfall:{baseId}:{wf?.exitValue}:{wf?.expenses}:{options}:holder_{h.key}_payout" build={holderBuilder(h.key, h.name)} context="{h.name} payout" class="font-semibold" /></td>
              <td class="r">{pctOf.get(h.key)}</td>
              <td class="r">{h.perShare ? fmtPrice(h.perShare) : '—'}</td>
              <td class="r">{h.multiple ? fmtMultiple(h.multiple, 2) : '—'}</td>
            </tr>
          {/snippet}
          <tbody>
            {#if groupBy === 'stakeholder'}
              {#each holders as h (h.key)}{@render holderRow(h, false)}{/each}
            {:else}
              {#each typeGroups as g (g.label)}
                <tr class="group-row">
                  <td>
                    <button type="button" class="flex items-center gap-2 font-semibold" aria-expanded={!!expanded[g.label]} onclick={() => (expanded = { ...expanded, [g.label]: !expanded[g.label] })}>
                      <ChevronRight size={14} class="chev {expanded[g.label] ? 'rotate-90' : ''}" aria-hidden="true" /><Swatch index={colorByKey.get(g.label) ?? null} />{g.label} <span class="font-normal text-text-muted">({g.hs.length})</span>
                    </button>
                  </td>
                  <td></td>
                  <td class="r">{fmtShares(g.shares)}</td>
                  <td class="r">{g.pref.gt(0) ? fmtMoney(g.pref, { dp: 0 }) : '—'}</td>
                  <td class="r">{g.part.gt(0) ? fmtMoney(g.part, { dp: 0 }) : '—'}</td>
                  <td class="r font-semibold">{fmtMoney(g.total)}</td>
                  <td class="r">{net.gt(0) ? fmtPct(g.total.div(net)) : '—'}</td>
                  <td></td><td></td>
                </tr>
                {#if expanded[g.label]}{#each g.hs as h (h.key)}{@render holderRow(h, true)}{/each}{/if}
              {/each}
            {/if}
          </tbody>
          <tfoot><tr><td>Total</td><td></td><td></td><td></td><td></td><td class="r">{fmtMoney(wf.netProceeds)}</td><td class="r">100.00%</td><td></td><td></td></tr></tfoot>
        </table>
      {/if}
    </section>
    {#if exitR && exitR.isZero()}
      <p class="text-sm text-text-muted" role="status">Move the slider to see who gets paid.</p>
    {/if}
    <p class="flex items-start gap-1.5 text-xs text-text-muted">
      <Info size={13} class="mt-px shrink-0" aria-hidden="true" />
      <span>
        {fromServer ? 'Figures confirmed by the server engine.' : 'Live figures from the in-browser engine; the server confirms them when you stop dragging.'}
        {#if unconverted}Unconverted SAFEs are modeled as converting at their cap on this exit, or taking their principal back if that pays more.{/if}
        {#each wf?.notes ?? [] as n (n)}{n} {/each}
        Modeling tool — not legal, tax or investment advice.
      </span>
    </p>
  {/if}
</div>

<style>
  .controls .cell {
    padding: 14px 18px 16px;
    min-width: 0;
  }
  @media (min-width: 1024px) {
    .controls .cell + .cell {
      border-left: 1px solid var(--color-border);
    }
  }
  @media (max-width: 1023px) {
    .controls .cell + .cell {
      border-top: 1px solid var(--color-border);
    }
  }
  .chip {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    height: 26px;
    padding: 0 10px;
    border-radius: var(--radius-pill);
    border: 1px solid var(--color-border);
    background: var(--color-surface);
    font-size: var(--text-xs);
    font-weight: 600;
    color: var(--color-text);
  }
  .chip:hover {
    border-color: var(--color-border-strong);
  }
  .chip[aria-pressed='true'] {
    border-color: var(--color-accent);
    background: var(--color-accent-soft);
  }
  .bp-mark {
    color: var(--color-trace);
    font-weight: 700;
    width: 1.1em;
    flex-shrink: 0;
  }
  :global(.chev) {
    transition: transform var(--duration-fast) var(--ease-out);
  }
</style>
