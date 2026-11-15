<script lang="ts">
  /**
   * Round modeler editor (flows F10.2, mockup). Inputs strip → KPI strip → before/after bands →
   * before/after table. The client engine recomputes on every input change and during slider
   * drags; Save PUTs the inputs and the server recomputes the stored result.
   */
  import { onDestroy, tick } from 'svelte';
  import Plus from '@lucide/svelte/icons/plus';
  import X from '@lucide/svelte/icons/x';
  import Check from '@lucide/svelte/icons/check';
  import Copy from '@lucide/svelte/icons/copy';
  import Columns2 from '@lucide/svelte/icons/columns-2';
  import ChartColumnDecreasing from '@lucide/svelte/icons/chart-column-decreasing';
  import Trash from '@lucide/svelte/icons/trash-2';
  import ArrowDown from '@lucide/svelte/icons/arrow-down';
  import ArrowUp from '@lucide/svelte/icons/arrow-up';
  import RefreshCw from '@lucide/svelte/icons/refresh-cw';
  import SearchX from '@lucide/svelte/icons/search-x';
  import Receipt from '@lucide/svelte/icons/receipt-text';
  import Info from '@lucide/svelte/icons/info';
  import Button from '../lib/components/Button.svelte';
  import IconButton from '../lib/components/IconButton.svelte';
  import NumberInput from '../lib/components/NumberInput.svelte';
  import Slider from '../lib/components/Slider.svelte';
  import Segmented from '../lib/components/Segmented.svelte';
  import Switch from '../lib/components/Switch.svelte';
  import Select from '../lib/components/Select.svelte';
  import TextInput from '../lib/components/TextInput.svelte';
  import Num from '../lib/components/Num.svelte';
  import Swatch from '../lib/components/Swatch.svelte';
  import Skeleton from '../lib/components/Skeleton.svelte';
  import EmptyState from '../lib/components/EmptyState.svelte';
  import ErrorCard from '../lib/components/ErrorCard.svelte';
  import Banner from '../lib/components/Banner.svelte';
  import Modal from '../lib/components/Modal.svelte';
  import BeforeAfterBars, { type BARow } from '../lib/charts/BeforeAfterBars.svelte';
  import type { SeriesColor } from '../lib/charts/series';
  import { resource, invalidate } from '../lib/stores/resource.svelte';
  import { getCap, getSafes, getStakeholders, getScenarios, keys } from '../lib/data';
  import { api, unwrap, unwrapWithResponse, ApiError, type Schemas } from '../lib/api/client';
  import { problemText, fieldErrorText } from '../lib/api/copy';
  import { session, seriesKey } from '../lib/stores/session.svelte';
  import { page } from '../lib/stores/page.svelte';
  import { toasts, announcer } from '../lib/stores/ui.svelte';
  import { shortcuts, modKey } from '../lib/stores/shortcuts.svelte';
  import { commands } from '../lib/stores/commands.svelte';
  import { explain, traceFromSteps } from '../lib/stores/explain.svelte';
  import { router, cpath } from '../lib/router.svelte';
  import { roundBase, roundParams, paletteIndex } from '../lib/model';
  import { solveRound, type RoundComputation } from '../lib/engine/round';
  import { Rational } from '../lib/engine/rational';
  import type { ExplainStep, ExplainTrace } from '../lib/engine/types';
  import {
    fmtDate,
    fmtMoney,
    fmtMoneyCompact,
    fmtPct,
    fmtPrice,
    fmtPts,
    fmtShares,
    fmtRelative,
    deltaTone,
    lrPercents,
    percentToRatio,
    ratioToPercent,
    canonicalDecimal,
  } from '../lib/format';

  type Scenario = Schemas['Scenario'];
  type RoundInputs = Schemas['RoundInputs'];

  const cid = $derived(router.route.params.cid as string);
  const scid = $derived(router.route.params.scid as string);

  const sc = resource(
    () => `scenario:${cid}:${scid}`,
    async () => {
      const { data, response } = await unwrapWithResponse(api.GET('/companies/{companyId}/scenarios/{scenarioId}', { params: { path: { companyId: cid, scenarioId: scid } } }));
      return { s: data, etag: response.headers.get('ETag') ?? `"${data.revision}"` };
    },
  );
  const baseAsOf = $derived(sc.data?.s.baseAsOf ?? null);
  const cap = resource(() => (baseAsOf ? keys.cap(cid, baseAsOf) : null), () => getCap(cid, baseAsOf));
  const safes = resource(() => keys.safes(cid, 'outstanding'), () => getSafes(cid, 'outstanding'));
  const people = resource(() => keys.stakeholders(cid), () => getStakeholders(cid));
  const siblings = resource(() => keys.scenarios(cid), () => getScenarios(cid));

  /* ---------------------------------------------------------------- editable state */
  let name = $state('');
  let inputs = $state<RoundInputs | null>(null);
  let savedJson = $state('');
  let etag = '';
  let savedAt = $state<string | null>(null);
  let loadedFor = '';
  let nameEl: HTMLInputElement | null = $state(null);

  $effect(() => {
    const d = sc.data;
    if (!d || loadedFor === `${d.s.id}:${d.s.revision}`) return;
    loadedFor = `${d.s.id}:${d.s.revision}`;
    adopt(d.s, d.etag);
  });

  function adopt(s: Scenario, tag: string) {
    name = s.name;
    const inp = structuredClone($state.snapshot(s.inputs) as RoundInputs);
    const money = (v: string) => (v ? canonicalDecimal(Rational.from(v), 2) : v);
    inp.preMoney = money(inp.preMoney);
    for (const i of inp.investors) i.amount = money(i.amount);
    inputs = inp;
    savedJson = JSON.stringify({ name: s.name, inputs: inp });
    etag = tag;
    savedAt = s.updatedAt;
    serverErrors = {};
    if (router.query.get('new') === '1') {
      router.setQuery({ new: null }, { replace: true });
      void tick().then(() => {
        nameEl?.focus();
        nameEl?.select();
      });
    }
  }

  const dirty = $derived(!!inputs && JSON.stringify({ name, inputs }) !== savedJson);

  // Every outstanding SAFE appears with its include flag (contract: RoundInputs.safes).
  $effect(() => {
    const list = safes.data;
    if (!list || !inputs) return;
    const have = new Set(inputs.safes.map((s) => s.safeId));
    const missing = list.filter((s) => !have.has(s.id));
    if (missing.length) inputs.safes = [...inputs.safes, ...missing.map((s) => ({ safeId: s.id, include: true }))];
  });

  /* ---------------------------------------------------------------- engine */
  let lastGood: RoundComputation | null = null;
  const base = $derived(cap.data ? roundBase(cap.data) : null);
  const outcome = $derived(base && inputs && safes.data ? solveRound(base, roundParams($state.snapshot(inputs) as RoundInputs, safes.data)) : null);
  const view = $derived.by(() => {
    if (outcome?.ok) {
      lastGood = outcome.value;
      return { comp: outcome.value, invalid: false };
    }
    return { comp: lastGood, invalid: !!outcome };
  });
  const comp = $derived(view.comp);
  const r = $derived(comp?.result ?? null);
  const engineError = $derived(outcome && !outcome.ok ? outcome.error : null);
  const emptyBase = $derived(!!cap.data && cap.data.totals.fullyDilutedShares === 0);

  /* ---------------------------------------------------------------- field errors */
  let serverErrors = $state<Record<string, string>>({});
  let preParse = $state<'invalid' | 'empty' | 'fraction' | 'negative' | 'precision' | null>(null);
  let poolParse = $state<string | null>(null);
  let attempted = $state(false);

  const nameError = $derived.by(() => {
    if (serverErrors['/name']) return serverErrors['/name'];
    if (!name.trim()) return 'Enter a scenario name.';
    if (name.length > 80) return 'Keep the name under 80 characters.';
    const other = siblings.data?.find((s) => s.id !== scid && s.name.toLowerCase() === name.trim().toLowerCase());
    return other ? `A scenario named ${name.trim()} already exists.` : null;
  });
  const investorErrors = $derived.by(() => {
    const out: Record<string, { name?: string; amount?: string }> = {};
    if (!inputs) return out;
    const seen = new Map<string, number>();
    inputs.investors.forEach((inv, i) => {
      const e: { name?: string; amount?: string } = {};
      const key = inv.name.trim().toLowerCase();
      if (!key) e.name = 'Choose or type the investor’s name.';
      else if (seen.has(key)) e.name = `${inv.name.trim()} is listed twice. Combine the amounts into one row.`;
      seen.set(key, i);
      if (!inv.amount || Rational.from(inv.amount).le(0)) e.amount = 'Enter an amount greater than 0.';
      const se = serverErrors[`/inputs/investors/${i}/amount`] ?? serverErrors[`/investors/${i}/amount`];
      if (se) e.amount = se;
      if (engineError?.pointer === `/investors/${i}/amount`) e.amount = engineError.message;
      if (e.name || e.amount) out[inv.rowId] = e;
    });
    return out;
  });
  const preError = $derived(
    preParse ? 'Enter a pre-money valuation, like 24m.' : engineError?.pointer === '/preMoney' ? engineError.message : (serverErrors['/inputs/preMoney'] ?? null),
  );
  const poolError = $derived(
    poolParse ? 'Enter a pool target between 0% and 50%.' : engineError?.pointer?.startsWith('/pool') ? engineError.message : (serverErrors['/inputs/pool/targetAvailable'] ?? null),
  );
  const safeError = $derived(engineError?.pointer === '/safes' ? engineError.message : null);
  const errorCount = $derived((nameError ? 1 : 0) + Object.keys(investorErrors).length + (preError ? 1 : 0) + (poolError ? 1 : 0) + (safeError ? 1 : 0));
  const inputsInvalid = $derived(view.invalid || Object.values(investorErrors).some((e) => e.amount));

  /* ---------------------------------------------------------------- input helpers */
  const preNum = $derived(inputs ? Number(inputs.preMoney || 0) : 0);
  const anchor = $derived(Number(sc.data?.s.preMoney ?? 0) || 10_000_000);
  const nice = (v: number, up: boolean) => {
    const p = 10 ** Math.floor(Math.log10(v));
    const steps = [1, 2, 2.5, 5, 10];
    const m = v / p;
    const k = up ? (steps.find((x) => x >= m - 1e-9) ?? 10) : ([...steps].reverse().find((x) => x <= m + 1e-9) ?? 1);
    return k * p;
  };
  // flows F10.2: 10% – 1000% of the scenario's anchor valuation, rounded to friendly ends.
  const preMin = $derived(Math.max(100_000, nice(anchor * 0.1, false)));
  const preMax = $derived(Math.max(nice(anchor * 10, true), preNum));
  const compact = (v: number) => fmtMoneyCompact(v, { dp: v % 1_000_000 === 0 || v < 1_000_000 ? 0 : 1 });
  const moneyStep = (v: number) => (v < 10_000_000 ? 50_000 : 250_000);
  const preMarks = $derived(
    [10_000_000, 25_000_000, 50_000_000, 100_000_000, 250_000_000].filter((m) => m > preMin * 1.4 && m < preMax / 1.4).map((v) => ({ value: v, label: compact(v) })),
  );

  function setPre(v: number) {
    if (!inputs) return;
    inputs.preMoney = canonicalDecimal(Rational.from(Math.round(v)), 2);
    preParse = null;
  }
  const poolPct = $derived(inputs?.pool.targetAvailable ? Number(ratioToPercent(inputs.pool.targetAvailable)) : 0);
  function setPoolPct(v: number) {
    if (!inputs) return;
    inputs.pool.targetAvailable = percentToRatio(String(Math.round(v * 100) / 100));
    poolParse = null;
  }
  let rowSeq = 0;
  function addInvestor() {
    if (!inputs) return;
    let id = '';
    do id = `inv${++rowSeq}`;
    while (inputs.investors.some((i) => i.rowId === id));
    inputs.investors = [...inputs.investors, { rowId: id, stakeholderId: null, name: '', amount: '' }];
    void tick().then(() => document.getElementById(`inv-${id}-name`)?.focus());
  }
  function removeInvestor(rowId: string) {
    if (!inputs || inputs.investors.length <= 1) return;
    inputs.investors = inputs.investors.filter((i) => i.rowId !== rowId);
  }
  function setInvestorName(i: number, v: string) {
    if (!inputs) return;
    const inv = inputs.investors[i];
    if (!inv) return;
    inv.name = v;
    const match = people.data?.find((p) => p.name.toLowerCase() === v.trim().toLowerCase());
    inv.stakeholderId = match?.id ?? null;
  }
  const traced = (f: string) => explain.tracedFields.has(f);

  /* ---------------------------------------------------------------- explain */
  const ctx = $derived(`${name || 'Scenario'} · base as of ${fmtDate(baseAsOf)} · fully diluted`);
  function extraSteps(c: RoundComputation): ExplainStep[] {
    const res = c.result;
    const newShares = res.investors.reduce((a, i) => a + i.shares, 0);
    const safeShares = res.safes.reduce((a, s) => a + s.shares, 0);
    return [
      {
        id: 'post_money',
        label: 'Post-money valuation',
        formula: 'Post-money = Pre-money + total raise',
        substituted: `${fmtMoney(res.preMoney)} + ${fmtMoney(res.totalRaise)} = ${fmtMoney(res.postMoney)}`,
        inputs: [
          { name: 'Pre-money valuation', value: res.preMoney, source: { kind: 'scenario_input', field: '/preMoney', label: 'Pre-money valuation' } },
          { name: 'Total raise', value: res.totalRaise, stepRef: 'total_raise' },
        ],
        value: res.postMoney,
        unit: 'money',
      },
      {
        id: 'total_raise',
        label: 'Total new money',
        formula: 'Raise = Σ investor amounts',
        substituted: res.investors.map((i) => fmtMoney(i.amount)).join(' + ') + ` = ${fmtMoney(res.totalRaise)}`,
        inputs: res.investors.map((i, k) => ({ name: i.name, value: i.amount, source: { kind: 'scenario_input' as const, field: `/investors/${k}/amount`, label: `${i.name} amount` } })),
        value: res.totalRaise,
        unit: 'money',
      },
      {
        id: 'new_investor_shares',
        label: 'New investor shares',
        formula: 'Σ floor(amount ÷ PPS) per investor',
        substituted: res.investors.map((i) => `${fmtShares(i.shares)}`).join(' + ') + ` = ${fmtShares(newShares)}`,
        inputs: res.investors.map((i) => ({ name: i.name, value: String(i.shares), stepRef: `new_shares_${i.rowId}` })),
        value: String(newShares),
        unit: 'shares',
      },
      {
        id: 'safe_conversion_shares',
        label: 'SAFE conversion shares',
        formula: 'Σ floor(principal ÷ conversion price) per converting SAFE',
        substituted: res.safes.length ? res.safes.map((s) => fmtShares(s.shares)).join(' + ') + ` = ${fmtShares(safeShares)}` : 'No SAFEs convert in this round.',
        inputs: res.safes.map((s) => ({ name: s.name, value: String(s.shares), stepRef: `safe_${s.safeId}_shares` })),
        value: String(safeShares),
        unit: 'shares',
      },
    ];
  }
  function builder(stepId: string, title: string): () => ExplainTrace | null {
    return () => {
      const c = view.comp;
      if (!c) return null;
      return traceFromSteps([...c.result.trace, ...extraSteps(c)], stepId, { title, context: ctx, explainId: `scenario:${scid}:${stepId}` });
    };
  }
  $effect(() =>
    explain.register((id) => {
      const pre = `scenario:${scid}:`;
      if (!id.startsWith(pre)) return null;
      const step = id.slice(pre.length);
      return builder(step, step.replace(/_/g, ' '));
    }),
  );

  /* ---------------------------------------------------------------- results */
  const palette = $derived(session.palette);
  const classOf = $derived.by(() => {
    const m = new Map<string, string>();
    const c = cap.data;
    if (!c) return m;
    const names = new Map(c.classes.map((k) => [k.shareClassId, k.name]));
    for (const s of c.stakeholders) {
      const parts = s.holdings.filter((h) => h.shares > 0).map((h) => names.get(h.shareClassId) ?? '');
      if (s.options.outstanding > 0) parts.push('Options');
      m.set(s.stakeholderId, parts.filter(Boolean).join(' + '));
    }
    return m;
  });
  const safeHolders = $derived(new Set(r?.safes.map((s) => s.stakeholderId) ?? []));
  const newClassName = $derived(inputs?.newClass.name ?? 'New class');

  interface Row {
    key: string;
    label: string;
    stakeholderId: string | null;
    group: string;
    isNew: boolean;
    cls: string;
    sharesBefore: number;
    sharesAfter: number;
    before: string;
    after: string;
    delta: string;
    color: SeriesColor;
    tag: string | null;
  }
  const rows = $derived.by((): Row[] => {
    if (!r) return [];
    const used = new Set(Object.values(palette));
    let next = 0;
    const freeColor = (): SeriesColor => {
      while (next < 8 && used.has(next)) next++;
      if (next >= 8) return null;
      used.add(next);
      return next++;
    };
    const list = r.rows.map((x) => {
      const isSafe = !!x.stakeholderId && safeHolders.has(x.stakeholderId);
      const isPool = x.group === 'pool_available';
      const base = x.stakeholderId ? (classOf.get(x.stakeholderId) ?? '') : '';
      let cls = base;
      if (isPool) cls = 'Options';
      else if (isSafe) cls = base ? `${base} + ${newClassName.replace(/ Preferred$/, '')}` : `SAFE → ${newClassName.replace(/ Preferred$/, '')}`;
      else if (x.newShares > 0) cls = base ? `${base} + ${newClassName.replace(/ Preferred$/, '')}` : newClassName.replace(/ Preferred$/, '');
      const color: SeriesColor = isPool ? 'pool' : x.stakeholderId ? (paletteIndex(palette, seriesKey(x.group, x.stakeholderId)) ?? null) : null;
      return {
        key: x.key,
        label: isPool ? 'Option pool' : x.label,
        stakeholderId: x.stakeholderId ?? null,
        group: x.group,
        isNew: x.isNew,
        cls,
        sharesBefore: x.sharesBefore,
        sharesAfter: x.sharesAfter,
        before: x.fdPctBefore,
        after: x.fdPctAfter,
        delta: x.deltaPp,
        color,
        tag: x.isNew ? 'New' : isSafe ? 'Converts' : null,
      };
    });
    for (const row of list) if (row.color === null && row.group !== 'pool_available') row.color = freeColor();
    return list;
  });
  // Order: existing holders by FD before, pool, then SAFE converters and new investors (mockup).
  const ordered = $derived(
    [...rows].sort((a, b) => {
      const rank = (x: Row) => (x.group === 'pool_available' ? 1 : x.isNew ? 3 : x.sharesBefore === 0 ? 2 : 0);
      return rank(a) - rank(b) || b.sharesBefore - a.sharesBefore || b.sharesAfter - a.sharesAfter;
    }),
  );
  let sortByDelta = $state<'none' | 'asc' | 'desc'>('none');
  const tableRows = $derived(
    sortByDelta === 'none' ? ordered : [...ordered].sort((a, b) => (sortByDelta === 'asc' ? 1 : -1) * Rational.from(a.delta).cmp(Rational.from(b.delta))),
  );
  const beforePct = $derived(lrPercents(ordered.map((x) => x.before)));
  const afterPct = $derived(lrPercents(ordered.map((x) => x.after)));
  const pctIndex = $derived(new Map(ordered.map((x, i) => [x.key, i])));
  const barRows = $derived<BARow[]>(
    ordered.map((x, i) => ({
      key: x.key,
      label: x.label,
      color: x.color,
      before: Rational.from(x.before).toNumber(),
      after: Rational.from(x.after).toNumber(),
      beforeText: beforePct[i] ?? '',
      afterText: afterPct[i] ?? '',
      deltaText: fmtPts(x.delta),
      sharesText: fmtShares(x.sharesAfter),
    })),
  );
  let selectedRow = $state<string | null>(null);

  const founders = $derived(r?.groups.find((g) => g.group === 'founders') ?? null);
  const topFounder = $derived(rows.filter((x) => x.group === 'founders').sort((a, b) => b.sharesBefore - a.sharesBefore)[0] ?? null);
  const newMoneyOwn = $derived(r ? Rational.sum(r.rows.filter((x) => x.isNew || r.investors.some((i) => i.stakeholderId && i.stakeholderId === x.stakeholderId)).map((x) => Rational.of(BigInt(r.investors.find((i) => (i.stakeholderId ?? `new:${i.rowId}`) === x.key)?.shares ?? 0), BigInt(Math.max(1, r.fdPost))))) : null);
  const newShares = $derived(r ? r.investors.reduce((a, i) => a + i.shares, 0) : 0);
  const totalNew = $derived(r ? r.fdPost - (cap.data?.totals.fullyDilutedShares ?? 0) : 0);

  const callouts = $derived.by(() => {
    const out: string[] = [];
    if (!r || !inputs) return out;
    if (inputs.pool.mode === 'pre' && r.poolTopUpShares > 0 && founders) {
      const fr = rows.filter((x) => x.group === 'founders');
      const share = fr.reduce((a, x) => a + x.sharesBefore, 0) / Math.max(1, (cap.data?.totals.fullyDilutedShares ?? 1) + r.safes.reduce((a, s) => a + s.shares, 0));
      const pp = Rational.of(BigInt(r.poolTopUpShares), BigInt(Math.max(1, r.fdPost))).toNumber() * share * 100;
      out.push(`Pre-money pool shuffle dilutes existing holders only: founders bear ${pp.toFixed(2)} pts of the ${fmtShares(r.poolTopUpShares)}-share top-up.`);
    }
    for (const s of r.safes) {
      if (s.term === 'cap') out.push(`${s.name}’s SAFE converts at the cap price ${fmtPrice(s.conversionPrice)}${s.discountPrice ? `, better than the discount price ${fmtPrice(s.discountPrice)}` : ''}.`);
      else if (s.term === 'discount') out.push(`${s.name}’s SAFE converts at the discount price ${fmtPrice(s.conversionPrice)}${s.capPrice ? `, better than the cap price ${fmtPrice(s.capPrice)}` : ''}.`);
    }
    const avail = cap.data?.totals.poolAvailable ?? 0;
    if (inputs.pool.mode !== 'none' && inputs.pool.sizing === 'target' && r.poolTopUpShares === 0 && avail > 0) {
      out.push(`The pool already has ${fmtPct(r.postPoolPct)} available — no top-up needed.`);
    }
    return out;
  });

  // Live region: announce 500 ms after inputs settle.
  let announceTimer: ReturnType<typeof setTimeout> | null = null;
  let firstAnnounce = true;
  $effect(() => {
    const res = r;
    const f = founders;
    if (!res) return;
    if (firstAnnounce) {
      firstAnnounce = false;
      return;
    }
    if (announceTimer) clearTimeout(announceTimer);
    announceTimer = setTimeout(() => {
      announcer.say(`Price per share ${fmtPrice(res.pricePerShare)}. Post-money ${fmtMoney(res.postMoney, { dp: 0 })}.${f ? ` Founders now own ${fmtPct(f.fdPctAfter)}.` : ''}`);
    }, 500);
  });
  onDestroy(() => {
    if (announceTimer) clearTimeout(announceTimer);
  });

  /* ---------------------------------------------------------------- save / duplicate / delete */
  let saving = $state(false);
  let conflict = $state(false);
  async function save(): Promise<boolean> {
    if (!inputs || saving) return false;
    attempted = true;
    if (errorCount > 0) {
      await tick();
      document.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus();
      toasts.error(`Fix ${errorCount} ${errorCount === 1 ? 'field' : 'fields'} to save.`);
      return false;
    }
    saving = true;
    try {
      const body = { name: name.trim(), baseAsOf: baseAsOf ?? undefined, inputs: $state.snapshot(inputs) as RoundInputs };
      const { data, response } = await unwrapWithResponse(
        api.PUT('/companies/{companyId}/scenarios/{scenarioId}', { params: { path: { companyId: cid, scenarioId: scid }, header: { 'If-Match': etag } }, body: { ...body, baseAsOf: body.baseAsOf ?? data0BaseAsOf() } }),
      );
      const tag = response.headers.get('ETag') ?? `"${data.revision}"`;
      loadedFor = `${data.id}:${data.revision}`;
      adopt(data, tag);
      // Keep the user's exact inputs (the server may canonicalise decimals).
      savedJson = JSON.stringify({ name, inputs });
      sc.set({ s: data, etag: tag });
      tripwire(data);
      invalidate(`scenarios:${cid}`);
      toasts.success(`Saved ${data.name}.`);
      return true;
    } catch (e) {
      if (e instanceof ApiError && e.status === 412) conflict = true;
      else if (e instanceof ApiError && e.status === 422 && e.errors.length) {
        const out: Record<string, string> = {};
        for (const fe of e.errors) out[fe.pointer.replace(/^\/scenario/, '')] = fieldErrorText(fe);
        serverErrors = out;
        toasts.error('The server couldn’t save these inputs. Fix the highlighted fields.');
      } else toasts.error(e instanceof ApiError ? problemText(e, 'the scenario') : 'Couldn’t save the scenario.');
      return false;
    } finally {
      saving = false;
    }
  }
  const data0BaseAsOf = () => sc.data?.s.baseAsOf ?? '';

  let mismatch = $state<string | null>(null);
  function tripwire(s: Scenario) {
    const local = view.comp?.result;
    if (!local || !s.result) return;
    if (local.pricePerShare !== s.result.pricePerShare) mismatch = `price per share (${fmtPrice(local.pricePerShare)} here, ${fmtPrice(s.result.pricePerShare)} on the server)`;
    else if (local.fdPost !== s.result.fdPost) mismatch = `fully diluted shares after (${fmtShares(local.fdPost)} here, ${fmtShares(s.result.fdPost)} on the server)`;
    else mismatch = null;
    if (mismatch) console.warn('[tranche] engine mismatch', { local, server: s.result });
  }

  async function reloadFromServer() {
    conflict = false;
    loadedFor = '';
    sc.reload();
  }

  let busy = $state(false);
  async function duplicate() {
    busy = true;
    try {
      const s = await unwrap(api.POST('/companies/{companyId}/scenarios', { params: { path: { companyId: cid } }, body: { sourceScenarioId: scid } }));
      invalidate(`scenarios:${cid}`);
      toasts.success(`Duplicated as ${s.name}.`);
      await router.navigate(cpath(cid, `/rounds/${s.id}`));
    } catch (e) {
      toasts.error(e instanceof ApiError ? problemText(e) : 'Couldn’t duplicate the scenario.');
    } finally {
      busy = false;
    }
  }
  let confirmDelete = $state(false);
  async function remove() {
    busy = true;
    try {
      await unwrap(api.DELETE('/companies/{companyId}/scenarios/{scenarioId}', { params: { path: { companyId: cid, scenarioId: scid } } }));
      invalidate(`scenarios:${cid}`);
      savedJson = JSON.stringify({ name, inputs });
      toasts.success(`Deleted ${name}.`);
      await router.navigate(cpath(cid, '/rounds'), { force: true });
    } catch (e) {
      toasts.error(e instanceof ApiError ? problemText(e) : 'Couldn’t delete the scenario.');
    } finally {
      busy = false;
      confirmDelete = false;
    }
  }
  async function refreshBase() {
    if (!inputs) return;
    const ok = await save();
    if (ok) {
      invalidate(`captable:${cid}`);
      cap.reload();
    }
  }

  /* ---------------------------------------------------------------- leave guard */
  let leaving = $state<{ to: string; resolve: (v: boolean) => void } | null>(null);
  $effect(() =>
    router.guard(
      (to) =>
        new Promise<boolean>((resolve) => {
          if (!dirty) return resolve(true);
          leaving = { to, resolve };
        }),
    ),
  );
  function settleLeave(v: 'save' | 'discard' | 'keep') {
    const l = leaving;
    leaving = null;
    if (!l) return;
    if (v === 'keep') return l.resolve(false);
    if (v === 'discard') return l.resolve(true);
    void save().then((ok) => l.resolve(ok));
  }
  function beforeunload(e: BeforeUnloadEvent) {
    if (dirty) e.preventDefault();
  }

  /* ---------------------------------------------------------------- chrome */
  const exitHref = $derived(cpath(cid, `/exit?scenario=${scid}`));
  const compareHref = $derived(cpath(cid, `/rounds/compare?ids=${[scid, ...(siblings.data ?? []).filter((s) => s.id !== scid).slice(0, 2).map((s) => s.id)].join(',')}`));
  $effect(() =>
    page.set({
      crumbs: [{ label: session.company?.name ?? '' }, { label: 'Round modeler', href: cpath(cid, '/rounds') }, { label: name || sc.data?.s.name || '…' }],
      title: name || 'Round scenario',
      status: !inputs ? null : dirty ? { text: 'Unsaved changes', tone: 'warn' } : { text: savedAt ? `Saved ${fmtRelative(savedAt)}` : 'Saved', tone: 'muted' },
      actions: topActions,
    }),
  );
  $effect(() =>
    shortcuts.register({
      'mod+s': () => void save(),
      d: () => void duplicate(),
      x: () => void router.navigate(exitHref),
    }),
  );
  $effect(() =>
    commands.registerPage([
      { id: 'round:save', label: 'Save scenario', group: 'This page', hint: `${modKey}S`, run: () => void save() },
      { id: 'round:dup', label: 'Duplicate scenario', group: 'This page', hint: 'D', run: () => void duplicate() },
      { id: 'round:exit', label: 'Model exit with this scenario', group: 'This page', hint: 'X', run: () => void router.navigate(exitHref) },
      { id: 'round:compare', label: 'Compare with other scenarios…', group: 'This page', run: () => void router.navigate(compareHref) },
      { id: 'round:explain-pps', label: 'Explain price per share', group: 'This page', keywords: 'explain pps', run: () => explain.showLocal(`scenario:${scid}:pps`, builder('pps', 'Price per share')) },
    ]),
  );
  const scenarioTabs = $derived((siblings.data ?? []).slice(0, 4));
  const shortName = (n: string) => n.replace(/^Series [A-Z]+\s*[—-]\s*/, '');
</script>

<svelte:window onbeforeunload={beforeunload} />

{#snippet topActions()}
  <Button icon={Columns2} href={compareHref}>Compare</Button>
  <Button variant="primary" icon={Check} onclick={() => void save()} loading={saving} loadingLabel="Saving…" kbd="{modKey}S">Save scenario</Button>
{/snippet}

<div class="mx-auto max-w-[1360px] space-y-3 px-6 py-5">
  {#if sc.error}
    {#if sc.error.status === 404}
      <div class="panel">
        <EmptyState icon={SearchX} title="This scenario doesn’t exist." body="It may have been deleted. Scenarios never touch the ledger.">
          {#snippet actions()}<Button variant="primary" href={cpath(cid, '/rounds')}>Back to scenarios</Button>{/snippet}
        </EmptyState>
      </div>
    {:else}
      <ErrorCard what="this scenario" error={sc.error} onretry={sc.reload} overviewHref={cpath(cid)} />
    {/if}
  {:else if cap.error}
    <ErrorCard what="the cap table for this scenario" error={cap.error} onretry={cap.reload} overviewHref={cpath(cid)} />
  {:else if !inputs || !sc.data}
    <div aria-busy="true" class="space-y-3">
      <span class="vh" role="status">Loading scenario…</span>
      <Skeleton w="120px" h="12px" /><Skeleton w="340px" h="30px" />
      <div class="panel grid grid-cols-4 gap-4 p-4">{#each [0, 1, 2, 3] as i (i)}<div class="space-y-2"><Skeleton w="60%" h="11px" /><Skeleton w="80%" h="22px" /><Skeleton h="8px" /></div>{/each}</div>
      <div class="panel grid grid-cols-5 gap-4 p-4">{#each [0, 1, 2, 3, 4] as i (i)}<div class="space-y-2"><Skeleton w="60%" h="11px" /><Skeleton w="70%" h="22px" /></div>{/each}</div>
      <Skeleton h="180px" /><Skeleton h="260px" />
    </div>
  {:else}
    <!-- Header -->
    <header class="flex flex-wrap items-end gap-x-6 gap-y-2">
      <div class="min-w-0 flex-1">
        <h1 class="vh" tabindex="-1">Round scenario: {name}</h1>
        <p class="caps-label">Priced round · pro forma</p>
        <label for="scenario-name" class="vh">Scenario name</label>
        <input
          id="scenario-name"
          bind:this={nameEl}
          bind:value={name}
          class="name-input page-title mt-0.5"
          maxlength="80"
          aria-invalid={attempted && !!nameError}
          aria-describedby={attempted && nameError ? 'scenario-name-error' : undefined}
          oninput={() => (serverErrors = { ...serverErrors, '/name': '' })}
        />
        {#if attempted && nameError}<p id="scenario-name-error" class="field-error">{nameError}</p>{/if}
      </div>
      {#if scenarioTabs.length > 1}
        <nav aria-label="Scenarios" class="seg">
          {#each scenarioTabs as s (s.id)}
            <a href={cpath(cid, `/rounds/${s.id}`)} aria-current={s.id === scid ? 'page' : undefined} class="tab-link {s.id === scid ? 'is-current' : ''}">
              {#if s.id === scid}<span class="dot" aria-hidden="true"></span>{/if}{shortName(s.name)}
            </a>
          {/each}
          <a href={cpath(cid, '/rounds')} class="tab-link">All…</a>
        </nav>
      {/if}
    </header>
    <div class="-mt-1 flex flex-wrap items-center gap-x-1 gap-y-1 text-xs text-text-muted">
      <span>Based on the cap table as of <span class="num text-text">{fmtDate(baseAsOf)}</span>. Scenarios never change the ledger.</span>
      <span class="ml-auto flex items-center gap-1">
        <Button size="sm" variant="ghost" icon={Copy} onclick={duplicate} loading={busy} kbd="D">Duplicate</Button>
        <Button size="sm" variant="ghost" icon={ChartColumnDecreasing} href={exitHref} kbd="X">Model exit with this</Button>
        <Button size="sm" variant="ghost" icon={Trash} onclick={() => (confirmDelete = true)}>Delete</Button>
      </span>
    </div>

    {#if sc.data.s.stale}
      <Banner tone="warn" role="status">
        Ledger changed since this was saved. Results below are recomputed on the current ledger as of {fmtDate(baseAsOf)}, so they may differ from the saved version. If this round is already recorded in the ledger, its shares are counted twice.
        <button class="ml-1 inline-flex items-center gap-1 font-semibold underline" onclick={refreshBase}><RefreshCw size={12} aria-hidden="true" />Refresh base</button>
      </Banner>
    {/if}
    {#if conflict}
      <Banner tone="danger" role="alert">
        Someone else saved this scenario while you were editing. <button class="font-semibold underline" onclick={reloadFromServer}>Load their version</button> (your unsaved changes will be discarded).
      </Banner>
    {/if}
    {#if mismatch}
      <Banner tone="danger" role="alert">
        The server computed a different result for {mismatch}. Showing the server’s saved value.
        <button class="font-semibold underline" onclick={() => void navigator.clipboard?.writeText(JSON.stringify({ local: view.comp?.result, scenario: sc.data?.s.result }, null, 2)).then(() => toasts.success('Copied details.'))}>Copy details</button>
      </Banner>
    {/if}

    {#if emptyBase}
      <div class="panel">
        <EmptyState icon={Receipt} title="There’s nothing to model yet" body="The cap table is empty on {fmtDate(baseAsOf)}. Add transactions in the ledger first.">
          {#snippet actions()}<Button variant="primary" href={cpath(cid, '/ledger')}>Go to ledger</Button>{/snippet}
        </EmptyState>
      </div>
    {:else}
      {#if attempted && errorCount > 0}
        <div class="banner banner-danger" role="alert">
          <h2 class="text-sm font-semibold">Fix {errorCount} {errorCount === 1 ? 'field' : 'fields'} to continue</h2>
        </div>
      {/if}

      <!-- Inputs -->
      <form aria-label="Round inputs" class="panel inputs grid lg:grid-cols-[0.9fr_1.35fr_1fr_0.95fr]" onsubmit={(e) => { e.preventDefault(); void save(); }}>
        <section class="cell" aria-labelledby="in-pre">
          <h2 id="in-pre" class="caps-label">Pre-money valuation</h2>
          <NumberInput id="pre-money" label="Pre-money valuation" labelHidden kind="money" required bind:value={inputs.preMoney} bind:parseError={preParse} error={preError} traceField="/preMoney" traced={traced('/preMoney')} class="mt-1" />
          <Slider
            label="Pre-money valuation"
            labelledby="in-pre"
            value={preNum}
            min={preMin}
            max={preMax}
            scale="log"
            step={moneyStep}
            format={compact}
            valuetext={(v) => `${fmtMoney(Math.round(v), { dp: 0 })} pre-money`}
            oninput={setPre}
            marks={preMarks}
            traceField="/preMoney"
            traced={traced('/preMoney')}
          />
        </section>

        <section class="cell" aria-labelledby="in-new">
          <div class="flex items-baseline justify-between gap-2">
            <h2 id="in-new" class="caps-label whitespace-nowrap">New money</h2>
            {#if r}<Num value={fmtMoney(r.totalRaise, { dp: 0 })} id="scenario:{scid}:total_raise" build={builder('total_raise', 'Total new money')} context="total raise" class="text-sm font-semibold" />{/if}
          </div>
          <ul class="mt-1.5 space-y-1.5">
            {#each inputs.investors as inv, i (inv.rowId)}
              {@const ie = investorErrors[inv.rowId]}
              <li class="inv-row">
                <div class="inv-name">
                  <label class="vh" for="inv-{inv.rowId}-name">Investor {i + 1} name</label>
                  <input
                    id="inv-{inv.rowId}-name"
                    class="input input-sm w-full"
                    value={inv.name}
                    list="investor-names"
                    placeholder="Investor name"
                    aria-invalid={attempted && !!ie?.name}
                    aria-describedby={attempted && ie?.name ? `inv-${inv.rowId}-name-error` : undefined}
                    oninput={(e) => setInvestorName(i, e.currentTarget.value)}
                  />
                </div>
                <NumberInput id="inv-{inv.rowId}-amount" label="{inv.name || `Investor ${i + 1}`} amount" labelHidden kind="money" size="sm" class="w-[8rem] shrink-0" bind:value={inv.amount} error={ie?.amount ?? null} traceField="/investors/{i}/amount" traced={traced(`/investors/${i}/amount`)} />
                {#if inputs.investors.length > 1}
                  <IconButton label="Remove {inv.name || `investor ${i + 1}`}" icon={X} size="sm" onclick={() => removeInvestor(inv.rowId)} />
                {/if}
              </li>
              {#if attempted && ie?.name}<p id="inv-{inv.rowId}-name-error" class="field-error">{ie.name}</p>{/if}
            {/each}
          </ul>
          <datalist id="investor-names">
            {#each people.data ?? [] as p (p.id)}<option value={p.name}></option>{/each}
          </datalist>
          <Button variant="link" size="sm" icon={Plus} class="mt-1.5" onclick={addInvestor}>Add investor</Button>
          {#if inputs.investors.length === 1 && inputs.investors[0]}
            {@const only = inputs.investors[0]}
            <Slider
              label="Raise"
              value={Number(only.amount || 0)}
              min={Math.max(100_000, Math.round(anchor * 0.02))}
              max={Math.max(anchor, Number(only.amount || 0))}
              scale="log"
              step={moneyStep}
              format={compact}
              valuetext={(v) => `Raise ${fmtMoney(Math.round(v), { dp: 0 })}`}
              oninput={(v) => (only.amount = canonicalDecimal(Rational.from(Math.round(v)), 2))}
              showLabels={false}
            />
          {/if}
        </section>

        <section class="cell" aria-labelledby="in-pool">
          <h2 id="in-pool" class="caps-label">Option pool target</h2>
          {#if inputs.pool.mode === 'none'}
            <p class="mt-1 text-sm text-text-muted">No pool change in this round.</p>
          {:else if inputs.pool.sizing === 'target'}
            <NumberInput
              id="pool-target"
              label="Target available pool after round"
              labelHidden
              kind="percent"
              suffix="%"
              value={ratioToPercent(inputs.pool.targetAvailable)}
              oninput={(v) => {
                if (!inputs) return;
                const n = Number(v);
                if (v === '' || n < 0 || n > 50) poolParse = 'range';
                else {
                  poolParse = null;
                  inputs.pool.targetAvailable = percentToRatio(v);
                }
              }}
              error={poolError}
              traceField="/pool/targetAvailable"
              traced={traced('/pool/targetAvailable')}
              class="mt-1"
            />
            <Slider
              label="Option pool target"
              labelledby="in-pool"
              value={poolPct}
              min={0}
              max={50}
              step={0.5}
              format={(v) => `${v}%`}
              valuetext={(v) => `${v}% pool available after the round`}
              oninput={setPoolPct}
              marks={[{ value: 10, label: '10%' }, { value: 20, label: '20%' }]}
              traceField="/pool/targetAvailable"
              traced={traced('/pool/targetAvailable')}
            />
          {:else}
            <NumberInput
              id="pool-exact"
              label="Shares to add to the pool"
              labelHidden
              kind="shares"
              value={inputs.pool.exactShares !== null && inputs.pool.exactShares !== undefined ? String(inputs.pool.exactShares) : ''}
              oninput={(v) => inputs && (inputs.pool.exactShares = v === '' ? null : Number(v))}
              error={poolError}
              class="mt-1"
            />
          {/if}
          <div class="mt-2 flex flex-wrap items-center gap-2">
            <Segmented compact label="Pool timing" value={inputs.pool.mode} options={[{ value: 'pre', label: 'Pre-money' }, { value: 'post', label: 'Post-money' }, { value: 'none', label: 'None' }]} onchange={(v) => inputs && (inputs.pool.mode = v)} />
            {#if inputs.pool.mode !== 'none'}
              <button
                type="button"
                class="text-xs font-semibold text-accent hover:underline"
                onclick={() => {
                  if (!inputs) return;
                  inputs.pool.sizing = inputs.pool.sizing === 'target' ? 'exact' : 'target';
                  if (inputs.pool.sizing === 'exact' && inputs.pool.exactShares == null) inputs.pool.exactShares = r?.poolTopUpShares ?? 0;
                  if (inputs.pool.sizing === 'target' && !inputs.pool.targetAvailable) inputs.pool.targetAvailable = '0.1';
                }}>{inputs.pool.sizing === 'target' ? 'Add exact shares instead' : 'Use a % target instead'}</button
              >
            {/if}
          </div>
        </section>

        <section class="cell" aria-labelledby="in-safe">
          <h2 id="in-safe" class="caps-label">SAFE conversion</h2>
          {#if safes.loading}
            <Skeleton h="14px" class="mt-2" />
          {:else if !safes.data?.length}
            <p class="mt-1.5 text-sm text-text-muted">No outstanding SAFEs to convert.</p>
          {:else}
            <ul class="mt-1 space-y-2">
              {#each safes.data as s (s.id)}
                {@const flag = inputs.safes.find((x) => x.safeId === s.id)}
                {@const out = r?.safes.find((x) => x.safeId === s.id)}
                <li>
                  <div class="flex items-center justify-between gap-2">
                    <span class="text-sm font-semibold">{s.stakeholder.name}</span>
                    <Switch id="safe-{s.id}" label="Convert {s.stakeholder.name}’s SAFE in this round" labelHidden checked={flag?.include ?? true} onchange={(v) => flag && (flag.include = v)} />
                  </div>
                  <p class="text-xs leading-relaxed text-text-muted">
                    <span class="num text-text">{fmtMoney(s.principal, { dp: 0 })}</span> post-money SAFE{s.valuationCap ? ' · cap ' : ''}{#if s.valuationCap}<span class="num text-text">{fmtMoney(s.valuationCap, { dp: 0 })}</span>{/if}{s.discount ? ` · ${fmtPct(s.discount, 0)} discount` : ''}
                    {#if out}
                      · converts at <Num value={fmtPrice(out.conversionPrice)} id="scenario:{scid}:safe_{s.id}_price" build={builder(`safe_${s.id}_price`, `${s.stakeholder.name}: conversion price`)} context="{s.stakeholder.name} SAFE conversion price" step="safe_{s.id}_price" />
                      <span class="tag ml-0.5">{out.term === 'cap' ? 'cap' : out.term === 'discount' ? 'discount' : 'round price'}</span>
                    {:else if flag && !flag.include}
                      · stays outstanding
                    {/if}
                  </p>
                </li>
              {/each}
            </ul>
            {#if safeError}<p class="field-error">{safeError}</p>{/if}
          {/if}
        </section>
      </form>

      <details class="panel terms">
        <summary class="px-4 py-2.5 text-sm font-semibold">New class terms <span class="ml-2 font-normal text-text-muted">{inputs.newClass.name} · {inputs.newClass.liquidationMultiple}× {inputs.newClass.participation === 'none' ? 'non-participating' : inputs.newClass.participation === 'full' ? 'participating' : 'capped participating'} · {inputs.newClass.seniorityMode === 'senior' ? 'senior' : 'pari passu'}</span></summary>
        <div class="grid gap-3 border-t border-border p-4 sm:grid-cols-2 lg:grid-cols-5">
          <TextInput id="nc-name" label="Class name" bind:value={inputs.newClass.name} maxlength={60} error={inputs.newClass.name.trim() ? null : 'Enter a class name.'} />
          <Select id="nc-seniority" label="Seniority" bind:value={inputs.newClass.seniorityMode} options={[{ value: 'senior', label: 'Senior to existing preferred' }, { value: 'pari_passu', label: 'Pari passu with most senior' }]} />
          <NumberInput id="nc-mult" label="Liquidation multiple" kind="multiple" suffix="×" bind:value={inputs.newClass.liquidationMultiple} />
          <Select id="nc-part" label="Participation" bind:value={inputs.newClass.participation} options={[{ value: 'none', label: 'Non-participating' }, { value: 'full', label: 'Participating' }, { value: 'capped', label: 'Participating, capped' }]} />
          {#if inputs.newClass.participation === 'capped'}
            <NumberInput id="nc-cap" label="Participation cap" kind="multiple" suffix="×" value={inputs.newClass.participationCapMultiple ?? ''} oninput={(v) => inputs && (inputs.newClass.participationCapMultiple = v || null)} />
          {:else}
            <NumberInput id="nc-conv" label="Conversion ratio" kind="multiple" bind:value={inputs.newClass.conversionRatio} />
          {/if}
          <p class="text-xs text-text-muted sm:col-span-2 lg:col-span-5">Shares round down to whole shares; the pool top-up rounds up. Price per share is carried exactly and issued at 6 dp (half-up).</p>
        </div>
      </details>

      <!-- Results -->
      <div class="results relative space-y-3" class:dim={inputsInvalid}>
        {#if inputsInvalid}<p class="overlay-msg" role="status">Fix the highlighted inputs to update results.</p>{/if}
        <div class="panel grid grid-cols-2 lg:grid-cols-5" aria-live="off">
          {#if r}
            <section class="kpi kpi-hero" aria-labelledby="k-pps">
              <h2 id="k-pps" class="caps-label">Price per share</h2>
              <p class="kpi-value mt-0.5"><Num value={fmtPrice(r.pricePerShare)} id="scenario:{scid}:pps" build={builder('pps', `Price per share, ${shortName(name) || 'scenario'}`)} context="price per share" step="pps" /></p>
              <p class="text-xs text-text-muted">{newClassName.replace(/ Preferred$/, '')} issue price</p>
            </section>
            <section class="kpi" aria-labelledby="k-post">
              <h2 id="k-post" class="caps-label">Post-money</h2>
              <p class="kpi-value mt-0.5"><Num value={fmtMoney(r.postMoney, { dp: 0 })} id="scenario:{scid}:post_money" build={builder('post_money', 'Post-money valuation')} context="post-money valuation" step="post_money" /></p>
              <p class="text-xs text-text-muted">New money owns <span class="num text-text">{fmtPct(newMoneyOwn)}</span></p>
            </section>
            <section class="kpi" aria-labelledby="k-fdpre">
              <h2 id="k-fdpre" class="caps-label">Pre-money FD</h2>
              <p class="kpi-value mt-0.5"><Num value={fmtShares(r.fdPre)} id="scenario:{scid}:fd_pre" build={builder('fd_pre', 'Pre-money fully diluted shares')} context="pre-money fully diluted shares" step="fd_pre" /></p>
              <p class="text-xs text-text-muted">
                {#if r.safes.length}+<Num value={fmtShares(r.safes.reduce((a, s) => a + s.shares, 0))} id="scenario:{scid}:safe_conversion_shares" build={builder('safe_conversion_shares', 'SAFE conversion shares')} context="SAFE conversion shares" /> SAFE<br />
                {/if}+<Num value={fmtShares(r.poolTopUpShares)} id="scenario:{scid}:pool_topup" build={builder('pool_topup', 'Option pool top-up')} context="pool top-up shares" step="pool_topup" /> pool
              </p>
            </section>
            <section class="kpi" aria-labelledby="k-new">
              <h2 id="k-new" class="caps-label">{newClassName.replace(/ Preferred$/, '')} shares</h2>
              <p class="kpi-value mt-0.5"><Num value={fmtShares(newShares)} id="scenario:{scid}:new_investor_shares" build={builder('new_investor_shares', 'New investor shares')} context="new investor shares" step="new_investor_shares" /></p>
              <p class="text-xs text-text-muted">{r.investors.length} {r.investors.length === 1 ? 'investor' : 'investors'} · new class</p>
            </section>
            <section class="kpi" aria-labelledby="k-dil">
              <h2 id="k-dil" class="caps-label">Founder dilution</h2>
              {#if founders}
                <p class="kpi-value mt-0.5 {deltaTone(founders.deltaPp) === 'neg' ? 'delta-neg' : ''}">{fmtPts(founders.deltaPp)}</p>
                <p class="text-xs whitespace-nowrap text-text-muted">
                  {#if topFounder}{topFounder.label.split(' ')[0]} <span class="num delta-neg">{fmtPct(topFounder.before)}</span> → <Num value={fmtPct(topFounder.after)} id="scenario:{scid}:holder_{topFounder.key}_after_pct" build={builder(`holder_${topFounder.key}_after_pct`, `${topFounder.label}, FD % after`)} context="{topFounder.label} ownership after" class="delta-neg" />{:else}founders {fmtPct(founders.fdPctBefore)} → {fmtPct(founders.fdPctAfter)}{/if}
                </p>
              {:else}
                <p class="kpi-value dash mt-0.5">—</p>
                <p class="text-xs text-text-muted">No founders on the cap table</p>
              {/if}
            </section>
          {:else}
            {#each [0, 1, 2, 3, 4] as i (i)}<div class="kpi space-y-2"><Skeleton w="60%" h="11px" /><Skeleton w="70%" h="22px" /></div>{/each}
          {/if}
        </div>

        <section class="panel p-4" aria-labelledby="own-h">
          <header class="flex flex-wrap items-baseline gap-x-3 gap-y-1">
            <h2 id="own-h" class="text-sm font-semibold">Ownership, fully diluted</h2>
            <p class="text-xs text-text-muted">Bands trace each holder from today to post-close</p>
          </header>
          <div class="mt-3">
            {#if r}
              <BeforeAfterBars rows={barRows} label="Fully diluted ownership before and after {name}" selected={selectedRow} onselect={(k) => (selectedRow = selectedRow === k ? null : k)} />
            {:else}<Skeleton h="120px" />{/if}
          </div>
        </section>

        {#if callouts.length}
          <div class="panel callouts divide-y divide-border">
            {#each callouts as c (c)}<p role="note" class="flex items-start gap-2.5 px-4 py-2.5 text-sm"><Info size={15} strokeWidth={1.7} class="mt-0.5 shrink-0 text-accent" aria-hidden="true" />{c}</p>{/each}
          </div>
        {/if}

        <section class="panel @container overflow-x-auto" aria-labelledby="ba-h">
          <h2 id="ba-h" class="vh">Before and after, by stakeholder</h2>
          <table class="tbl dense ba">
            <caption class="vh">Shares and fully diluted ownership today and after {name}</caption>
            <thead>
              <tr>
                <th scope="col">Stakeholder</th>
                <th scope="col" class="hidden @[880px]:table-cell">Class</th>
                <th scope="col" class="r">Shares<span class="grp">today</span></th>
                <th scope="col" class="r">FD %<span class="grp">today</span></th>
                <th scope="col" class="r after">Shares<span class="grp">post-close</span></th>
                <th scope="col" class="r after">FD %<span class="grp">post-close</span></th>
                <th scope="col" class="r" aria-sort={sortByDelta === 'none' ? 'none' : sortByDelta === 'asc' ? 'ascending' : 'descending'}>
                  <button class="sort-btn" onclick={() => (sortByDelta = sortByDelta === 'none' ? 'asc' : sortByDelta === 'asc' ? 'desc' : 'none')}>
                    Change{#if sortByDelta === 'asc'}<ArrowUp size={11} aria-hidden="true" />{:else if sortByDelta === 'desc'}<ArrowDown size={11} aria-hidden="true" />{/if}
                  </button>
                </th>
              </tr>
            </thead>
            <tbody>
              {#each tableRows as x (x.key)}
                {@const i = pctIndex.get(x.key) ?? 0}
                <tr aria-selected={selectedRow === x.key} onclick={() => (selectedRow = selectedRow === x.key ? null : x.key)}>
                  <td>
                    <span class="flex items-center gap-2.5">
                      <Swatch index={x.color} />
                      {#if x.stakeholderId && !x.isNew}<a class="font-semibold no-underline hover:underline" href={cpath(cid, `/stakeholders/${x.stakeholderId}`)}>{x.label}</a>{:else}<span class="font-semibold">{x.label}</span>{/if}
                      {#if x.group === 'pool_available'}<span class="text-xs text-text-muted">unallocated</span>{/if}
                      {#if x.tag}<span class="tag {x.isNew ? 'tag-new' : ''}">{x.tag}</span>{/if}
                    </span>
                  </td>
                  <td class="muted cls hidden @[880px]:table-cell" title={x.cls}>{x.cls || '—'}</td>
                  <td class="r">{x.sharesBefore ? fmtShares(x.sharesBefore) : '—'}</td>
                  <td class="r">{x.sharesBefore ? beforePct[i] : '—'}</td>
                  <td class="r after">{fmtShares(x.sharesAfter)}</td>
                  <td class="r after"><Num value={afterPct[i] ?? ''} id="scenario:{scid}:holder_{x.key}_after_pct" build={builder(`holder_${x.key}_after_pct`, `${x.label}, FD % after`)} context="{x.label} ownership after" /></td>
                  <td class="r">
                    <span class="num inline-flex items-center gap-1 delta-{deltaTone(x.delta)}">
                      {#if deltaTone(x.delta) === 'neg'}<ArrowDown size={11} aria-hidden="true" />{:else if deltaTone(x.delta) === 'pos'}<ArrowUp size={11} aria-hidden="true" />{/if}{fmtPts(x.delta)}
                    </span>
                  </td>
                </tr>
              {/each}
            </tbody>
            {#if r}
              <tfoot>
                <tr>
                  <td>Total fully diluted</td>
                  <td class="muted hidden @[880px]:table-cell">{rows.length} holders</td>
                  <td class="r">{fmtShares(cap.data?.totals.fullyDilutedShares ?? 0)}</td>
                  <td class="r">100.00%</td>
                  <td class="r after"><Num value={fmtShares(r.fdPost)} id="scenario:{scid}:fd_post" build={builder('fd_post', 'Post-money fully diluted shares')} context="post-money fully diluted shares" step="fd_post" /></td>
                  <td class="r after">100.00%</td>
                  <td class="r"><span class="num tag tag-trace">+{fmtShares(totalNew)}</span></td>
                </tr>
              </tfoot>
            {/if}
          </table>
        </section>
        <p class="text-xs text-text-muted">Modeling tool — not legal, tax or investment advice. Engine <span class="num">{sc.data.s.engineVersion}</span> on the server; live results from the in-browser engine.</p>
      </div>
    {/if}
  {/if}
</div>

{#if confirmDelete}
  <Modal title="Delete scenario {name}?" alert onclose={() => (confirmDelete = false)}>
    <p class="text-sm">This doesn’t touch the ledger.</p>
    {#snippet actions()}
      <Button onclick={() => (confirmDelete = false)}>Cancel</Button>
      <Button variant="danger" onclick={remove} loading={busy}>Delete scenario</Button>
    {/snippet}
  </Modal>
{/if}

{#if leaving}
  <Modal title="Save changes to {name}?" alert onclose={() => settleLeave('keep')}>
    <p class="text-sm">You have unsaved changes to this scenario.</p>
    {#snippet actions()}
      <Button onclick={() => settleLeave('keep')}>Keep editing</Button>
      <Button onclick={() => settleLeave('discard')}>Discard</Button>
      <Button variant="primary" onclick={() => settleLeave('save')}>Save</Button>
    {/snippet}
  </Modal>
{/if}

<style>
  .name-input {
    field-sizing: content;
    min-width: 8ch;
    max-width: 100%;
    background: transparent;
    border: 1px solid transparent;
    border-radius: var(--radius-sm);
    margin-left: -6px;
    padding: 0 6px;
    color: var(--color-text);
  }
  .name-input:hover {
    border-color: var(--color-border);
  }
  .name-input:focus-visible {
    outline: none;
    border-color: var(--color-focus);
    box-shadow: var(--shadow-focus);
  }
  .name-input[aria-invalid='true'] {
    border-color: var(--color-danger);
  }
  .tab-link {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 12px;
    border-radius: var(--radius-sm);
    font-size: var(--text-sm);
    color: var(--color-text-muted);
    text-decoration: none;
    white-space: nowrap;
  }
  .tab-link:hover {
    color: var(--color-text);
  }
  .tab-link.is-current {
    background: var(--color-surface);
    color: var(--color-text);
    font-weight: 600;
    box-shadow: var(--shadow-xs);
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--color-warning);
  }
  .inputs .cell {
    padding: 14px 18px 16px;
    border-color: var(--color-border);
    min-width: 0;
  }
  @media (min-width: 1024px) {
    .inputs .cell + .cell {
      border-left: 1px solid var(--color-border);
    }
  }
  @media (max-width: 1023px) {
    .inputs .cell + .cell {
      border-top: 1px solid var(--color-border);
    }
  }
  .inv-row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 6px;
  }
  /* The name gets the room; when the column is too narrow for a readable name, the amount wraps below it. */
  .inv-name {
    flex: 1 1 9.5rem;
    min-width: 9.5rem;
  }
  .inv-row :global(.field-error) {
    font-size: var(--text-2xs);
  }
  .terms summary {
    cursor: pointer;
    list-style-position: inside;
  }
  .kpi {
    padding: 12px 16px;
    border-color: var(--color-border);
  }
  .kpi + .kpi {
    border-left: 1px solid var(--color-border);
  }
  .kpi-hero {
    box-shadow: inset 0 -2px 0 var(--color-trace-line);
  }
  .results.dim > :not(.overlay-msg) {
    opacity: 0.5;
  }
  .overlay-msg {
    position: sticky;
    top: 8px;
    z-index: 5;
    margin: 0 auto;
    width: fit-content;
    padding: 6px 12px;
    border-radius: var(--radius-pill);
    background: var(--color-surface-raised);
    border: 1px solid var(--color-border-strong);
    box-shadow: var(--shadow-md);
    font-size: var(--text-sm);
    font-weight: 600;
  }
  .sort-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font: inherit;
    letter-spacing: inherit;
    text-transform: inherit;
    color: inherit;
  }
  .ba tbody tr {
    cursor: default;
  }
  .ba .cls {
    max-width: 11rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
