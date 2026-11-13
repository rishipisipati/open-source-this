<script lang="ts">
  /**
   * Transaction drawer (flows F6): add (8 types incl. authorize_pool), view, edit (= correction),
   * duplicate and void. Client rules on blur, then debounced server dry-run (`validateTransaction`)
   * for as-of limits, dv values and the live impact preview. Writes send If-Match.
   */
  import { tick, untrack } from 'svelte';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Copy from '@lucide/svelte/icons/copy';
  import Ban from '@lucide/svelte/icons/ban';
  import Drawer from '../components/Drawer.svelte';
  import Button from '../components/Button.svelte';
  import TextInput from '../components/TextInput.svelte';
  import NumberInput from '../components/NumberInput.svelte';
  import Select from '../components/Select.svelte';
  import Combobox, { type ComboOption } from '../components/Combobox.svelte';
  import Segmented from '../components/Segmented.svelte';
  import Checkbox from '../components/Checkbox.svelte';
  import Modal from '../components/Modal.svelte';
  import Num from '../components/Num.svelte';
  import Skeleton from '../components/Skeleton.svelte';
  import Banner from '../components/Banner.svelte';
  import VestingChart from '../charts/VestingChart.svelte';
  import { api, unwrap, ApiError, ifMatchLedger, noteLedgerVersion, type Schemas, type FieldError } from '../api/client';
  import { fieldErrorText, problemText } from '../api/copy';
  import { resource } from '../stores/resource.svelte';
  import { getCap, getClasses, getGrants, getSafes, getStakeholders, keys } from '../data';
  import { session } from '../stores/session.svelte';
  import { toasts } from '../stores/ui.svelte';
  import { router, cpath } from '../router.svelte';
  import { TX_TYPES, txMeta, type TxType } from '../txtypes';
  import { KIND_LABEL } from '../model';
  import { Rational } from '../engine/rational';
  import { addMonths, formatISO, parseDate, vestingSchedule, frequencyMonths, type Frequency } from '../engine/vesting';
  import { fmtDate, fmtMoney, fmtPct, fmtPrice, fmtPts, fmtShares, fmtTimestamp, percentToRatio, ratioToPercent, todayISO } from '../format';

  interface Props {
    cid: string;
    txid?: string | null;
    initialType?: TxType | null;
    prefill?: Record<string, string>;
    onclose: () => void;
    ondone: (seq: number, id: string) => void;
  }
  let { cid, txid = null, initialType = null, prefill = {}, onclose, ondone }: Props = $props();

  const today = todayISO();
  type Mode = 'new' | 'view' | 'edit';
  let mode = $state<Mode>(untrack(() => (txid ? 'view' : 'new')));
  let type = $state<TxType | null>(untrack(() => initialType));

  // ---------------------------------------------------------------- data for selects
  const people = resource(() => keys.stakeholders(cid), () => getStakeholders(cid));
  const classes = resource(() => keys.classes(cid), () => getClasses(cid));
  const grants = resource(() => keys.grants(cid, '', 'outstanding'), () => getGrants(cid, { status: 'outstanding' }));
  const safes = resource(() => keys.safes(cid, 'outstanding'), () => getSafes(cid, 'outstanding'));
  const cap = resource(() => keys.cap(cid, today), () => getCap(cid));
  const existing = resource(
    () => (txid ? `tx:${cid}:detail:${txid}` : null),
    async () => unwrap(api.GET('/companies/{companyId}/transactions/{transactionId}', { params: { path: { companyId: cid, transactionId: txid as string } } })),
  );
  const loadingOptions = $derived(people.loading || classes.loading);

  const palette = $derived(session.palette);
  const personOpts = $derived<ComboOption[]>(
    (people.data ?? []).map((p) => ({ value: p.id, label: p.name, meta: KIND_LABEL[p.kind], swatch: palette[p.id] !== undefined && (palette[p.id] as number) < 8 ? (palette[p.id] as number) : null })),
  );
  const nonPoolClasses = $derived((classes.data ?? []).filter((c) => c.kind !== 'option_pool'));
  const poolClasses = $derived((classes.data ?? []).filter((c) => c.kind === 'option_pool'));
  const prefClasses = $derived((classes.data ?? []).filter((c) => c.kind === 'preferred'));
  const nameOf = (id: string) => people.data?.find((p) => p.id === id)?.name ?? '—';
  const classOf = (id: string) => classes.data?.find((c) => c.id === id);

  // ---------------------------------------------------------------- form state
  const blank = () => ({
    effectiveDate: today,
    note: '',
    documentRef: '',
    stakeholderId: '',
    shareClassId: '',
    poolClassId: '',
    quantity: '',
    pricePerShare: '',
    certificateId: '',
    optionType: 'iso',
    strikePrice: '',
    vestingStartDate: today,
    vestingMonths: '48',
    cliffMonths: '12',
    vestingFrequency: 'monthly',
    expirationDate: formatISO(addMonths(parseDate(today), 120)),
    grantId: '',
    fromStakeholderId: '',
    toStakeholderId: '',
    target: 'options',
    returnToPool: true,
    reason: '',
    repurchasePricePerShare: '',
    principal: '',
    valuationCap: '',
    discountPct: '',
    safeId: '',
    roundPricePerShare: '',
    companyCapitalization: '',
    override: false,
    sharesOverride: '',
  });
  type Form = ReturnType<typeof blank>;
  let f = $state<Form>(blank());
  let initial = $state(JSON.stringify(blank()));
  let touched = $state<Record<string, boolean>>({});
  let submitted = $state(false);
  type Reason = 'invalid' | 'empty' | 'fraction' | 'negative' | 'precision';
  // Every bound key starts as null: `bind:parseError` can't bind to an undefined property (fallback prop).
  let parseErr = $state<Record<string, Reason | null>>({
    quantity: null,
    pricePerShare: null,
    strikePrice: null,
    repurchasePricePerShare: null,
    principal: null,
    valuationCap: null,
    discountPct: null,
    roundPricePerShare: null,
  });
  let serverErrs = $state<FieldError[]>([]);
  let dv = $state<Schemas['ValidateResult']['derived']>({});
  let impact = $state<Schemas['ValidateResult']['impact']>(null);
  let formAlert = $state<string | null>(null);
  let saving = $state(false);
  let reason = $state('Corrected');
  let datesTouched = $state({ vestingStart: false, expiration: false });

  // Apply prefill (from contextual buttons / duplicate) once options are known.
  let prefilled = false;
  $effect(() => {
    if (prefilled) return;
    prefilled = true;
    untrack(() => {
      for (const [k, v] of Object.entries(prefill)) if (k in f) (f as Record<string, unknown>)[k] = v;
      if (prefill.grantId) f.target = 'options';
      initial = JSON.stringify(f);
    });
  });

  // Default selects once lists load.
  $effect(() => {
    if (type === 'grant_options' && !f.poolClassId && poolClasses[0]) f.poolClassId = poolClasses[0].id;
    if (type === 'authorize_pool' && !f.poolClassId && poolClasses[0]) f.poolClassId = poolClasses[0].id;
    if (type === 'convert' && !f.shareClassId && prefClasses.length === 1 && prefClasses[0]) f.shareClassId = prefClasses[0].id;
  });
  // Grant: vesting start & expiration follow the grant date until edited.
  $effect(() => {
    const d = f.effectiveDate;
    untrack(() => {
      if (!/^\d{4}-\d{2}-\d{2}$/.test(d)) return;
      if (!datesTouched.vestingStart) f.vestingStartDate = d;
      if (!datesTouched.expiration) f.expirationDate = formatISO(addMonths(parseDate(d), 120));
    });
  });
  // Convert: prefill company capitalization from the server's dv default.
  $effect(() => {
    const dc = dv.defaultCompanyCapitalization;
    if (type === 'convert' && dc && !touched.companyCapitalization && !f.companyCapitalization) f.companyCapitalization = String(dc);
  });

  // Load an existing transaction into the form.
  $effect(() => {
    const t = existing.data;
    if (!t) return;
    untrack(() => {
      type = t.type;
      const i = t.input as Record<string, unknown>;
      const nf = blank();
      for (const [k, v] of Object.entries(i)) {
        if (k in nf && v !== null && v !== undefined) (nf as Record<string, unknown>)[k] = typeof v === 'number' ? String(v) : v;
      }
      if (typeof i.discount === 'string') nf.discountPct = ratioToPercent(i.discount);
      if (i.sharesOverride) nf.override = true;
      datesTouched = { vestingStart: true, expiration: true };
      f = nf;
      initial = JSON.stringify(nf);
    });
  });

  const dirty = $derived(mode !== 'view' && JSON.stringify(f) !== initial);
  const meta = $derived(type ? txMeta(type) : null);

  // ---------------------------------------------------------------- payload
  function payload(): Record<string, unknown> {
    const n = (s: string) => (s === '' ? undefined : Number(s));
    const o = (s: string) => (s === '' ? null : s);
    const common = { type, effectiveDate: f.effectiveDate, note: o(f.note.trim()), documentRef: o(f.documentRef.trim()) };
    switch (type) {
      case 'issue_shares':
        return { ...common, stakeholderId: o(f.stakeholderId) ?? undefined, shareClassId: o(f.shareClassId) ?? undefined, quantity: n(f.quantity), pricePerShare: o(f.pricePerShare), certificateId: o(f.certificateId.trim()) };
      case 'grant_options':
        return {
          ...common,
          stakeholderId: o(f.stakeholderId) ?? undefined,
          poolClassId: o(f.poolClassId) ?? undefined,
          quantity: n(f.quantity),
          optionType: f.optionType,
          strikePrice: o(f.strikePrice) ?? undefined,
          vestingStartDate: f.vestingStartDate,
          vestingMonths: n(f.vestingMonths),
          cliffMonths: n(f.cliffMonths),
          vestingFrequency: f.vestingFrequency,
          expirationDate: o(f.expirationDate),
        };
      case 'exercise':
        return { ...common, grantId: o(f.grantId) ?? undefined, quantity: n(f.quantity) };
      case 'transfer':
        return { ...common, fromStakeholderId: o(f.fromStakeholderId) ?? undefined, toStakeholderId: o(f.toStakeholderId) ?? undefined, shareClassId: o(f.shareClassId) ?? undefined, quantity: n(f.quantity), pricePerShare: o(f.pricePerShare) };
      case 'cancel':
        return f.target === 'options'
          ? { ...common, target: 'options', grantId: o(f.grantId) ?? undefined, quantity: n(f.quantity), returnToPool: f.returnToPool, reason: o(f.reason) ?? undefined }
          : { ...common, target: 'shares', stakeholderId: o(f.stakeholderId) ?? undefined, shareClassId: o(f.shareClassId) ?? undefined, quantity: n(f.quantity), reason: o(f.reason) ?? undefined, repurchasePricePerShare: o(f.repurchasePricePerShare) };
      case 'issue_safe':
        return { ...common, stakeholderId: o(f.stakeholderId) ?? undefined, principal: o(f.principal) ?? undefined, safeType: 'post_money', valuationCap: o(f.valuationCap), discount: f.discountPct === '' ? null : percentToRatio(f.discountPct) };
      case 'convert':
        return {
          ...common,
          safeId: o(f.safeId) ?? undefined,
          shareClassId: o(f.shareClassId) ?? undefined,
          roundPricePerShare: o(f.roundPricePerShare) ?? undefined,
          companyCapitalization: f.companyCapitalization === '' ? null : Number(f.companyCapitalization),
          sharesOverride: f.override && f.sharesOverride ? Number(f.sharesOverride) : null,
        };
      case 'authorize_pool':
        return { ...common, poolClassId: o(f.poolClassId) ?? undefined, quantity: n(f.quantity) };
      default:
        return common;
    }
  }

  // ---------------------------------------------------------------- client rules (exact UX copy)
  const selGrant = $derived(grants.data?.find((g) => g.id === f.grantId) ?? null);
  const selSafe = $derived(safes.data?.find((s) => s.id === f.safeId) ?? null);
  const holderRow = $derived(cap.data?.stakeholders.find((r) => r.stakeholderId === (type === 'transfer' ? f.fromStakeholderId : f.stakeholderId)) ?? null);

  const clientErrs = $derived.by(() => {
    const e: Record<string, string> = {};
    const req = (k: keyof Form, msg: string) => {
      if (!String(f[k]).trim()) e[k] = msg;
    };
    if (!/^\d{4}-\d{2}-\d{2}$/.test(f.effectiveDate)) e.effectiveDate = 'Enter a date, like 2026-11-12.';
    else if (f.effectiveDate > today) e.effectiveDate = 'The date can’t be in the future. Ledger entries record what already happened — use the round modeler for what-ifs.';
    else if (session.company?.incorporationDate && f.effectiveDate < session.company.incorporationDate) e.effectiveDate = `The date can’t be before the incorporation date (${fmtDate(session.company.incorporationDate)}).`;
    if (f.note.length > 1000) e.note = `Keep the note under 1,000 characters (${fmtShares(f.note.length)} now).`;
    if (f.documentRef.length > 200) e.documentRef = 'Keep the reference under 200 characters.';
    const qty = (msg: string) => {
      if (parseErr.quantity === 'fraction' || parseErr.quantity === 'invalid') e.quantity = msg;
      else if (!f.quantity || f.quantity === '0') e.quantity = msg;
    };
    switch (type) {
      case 'issue_shares':
        req('stakeholderId', 'Choose who receives the shares.');
        req('shareClassId', 'Choose a share class.');
        qty('Enter a whole number of shares, like 10,000.');
        if (parseErr.pricePerShare === 'negative') e.pricePerShare = 'Price can’t be negative.';
        else if (parseErr.pricePerShare) e.pricePerShare = 'Enter a price like 0.0001 (up to 6 decimal places).';
        else if (!f.pricePerShare && classOf(f.shareClassId)?.kind === 'preferred') e.pricePerShare = 'Enter the price paid per share, like 1.2345.';
        break;
      case 'grant_options': {
        req('stakeholderId', 'Choose who receives the grant.');
        req('poolClassId', 'Choose the option pool this grant comes from.');
        qty('Enter a whole number of options, like 25,000.');
        if (!f.strikePrice || parseErr.strikePrice || Rational.from(f.strikePrice || '0').le(0)) e.strikePrice = 'Enter the strike price per share, like 0.42.';
        if (!f.vestingStartDate) e.vestingStartDate = 'Enter the vesting start date.';
        else if (f.vestingStartDate < formatISO(addMonths(parseDate(f.effectiveDate || today), -12))) e.vestingStartDate = 'Vesting start can be at most 1 year before the grant date.';
        const period = Number(f.vestingMonths);
        if (!f.vestingMonths || period < 1 || period > 120) e.vestingMonths = 'Enter the total vesting period in months, between 1 and 120.';
        else {
          if (Number(f.cliffMonths || 0) > period) e.cliffMonths = `The cliff can’t be longer than the vesting period (${period} months).`;
          const k = frequencyMonths[f.vestingFrequency as Frequency];
          if (period % k !== 0) e.vestingFrequency = `A ${period}-month period doesn’t divide evenly into ${f.vestingFrequency === 'quarterly' ? 'quarterly' : 'annual'} installments. Use a period that’s a multiple of ${k} months.`;
        }
        if (f.expirationDate && f.expirationDate <= f.effectiveDate) e.expirationDate = 'Expiration must be after the grant date.';
        break;
      }
      case 'exercise':
        req('grantId', 'Choose the grant being exercised.');
        qty('Enter a whole number of options to exercise.');
        if (selGrant && f.quantity && Number(f.quantity) > selGrant.exercisable && !e.quantity) e.quantity = `Only ${fmtShares(selGrant.exercisable)} options are vested and unexercised on ${fmtDate(today)}. Reduce the quantity.`;
        if (selGrant && f.effectiveDate > selGrant.expirationDate) e.grantId = `This grant expired on ${fmtDate(selGrant.expirationDate)}. Expired options can’t be exercised.`;
        break;
      case 'transfer':
        req('fromStakeholderId', 'Choose who is transferring shares.');
        req('shareClassId', 'Choose the class being transferred.');
        qty('Enter a whole number of shares, like 10,000.');
        req('toStakeholderId', 'Choose who receives the shares.');
        if (f.toStakeholderId && f.toStakeholderId === f.fromStakeholderId) e.toStakeholderId = 'A transfer needs two different stakeholders.';
        if (parseErr.pricePerShare) e.pricePerShare = 'Enter a price like 2.50, or leave it blank.';
        break;
      case 'cancel':
        if (f.target === 'options') req('grantId', 'Choose the grant to cancel.');
        else {
          req('stakeholderId', 'Choose the holding to cancel.');
          req('shareClassId', 'Choose the holding to cancel.');
          if (parseErr.repurchasePricePerShare) e.repurchasePricePerShare = 'Enter the repurchase price, like 0.0001.';
        }
        qty('Enter a whole number of shares, like 10,000.');
        if (f.target === 'options' && selGrant && f.quantity && Number(f.quantity) > selGrant.outstanding && !e.quantity) e.quantity = `Only ${fmtShares(selGrant.outstanding)} options are still outstanding on this grant. Reduce the quantity.`;
        req('reason', 'Choose a reason.');
        break;
      case 'issue_safe':
        req('stakeholderId', 'Choose the investor.');
        if (!f.principal || parseErr.principal || Rational.from(f.principal || '0').le(0)) e.principal = 'Enter the investment amount, like 500,000.';
        if (parseErr.valuationCap || (f.valuationCap && Rational.from(f.valuationCap).le(0))) e.valuationCap = 'Enter the post-money valuation cap, like 10m, or leave it blank.';
        if (parseErr.discountPct || (f.discountPct && (Rational.from(f.discountPct).lt(0) || Rational.from(f.discountPct).ge(100)))) e.discountPct = 'Enter a discount between 0 and 100%, like 20, or leave it blank.';
        if (!f.valuationCap && f.discountPct === '' && !e.valuationCap) e.valuationCap = 'Add a valuation cap, a discount, or both. An uncapped SAFE with no discount converts at the round price — if that’s intended, set Discount to 0.';
        if (f.valuationCap && f.principal && Rational.from(f.valuationCap).lt(f.principal)) e.valuationCap = `The valuation cap (${fmtMoney(f.valuationCap)}) is lower than the investment (${fmtMoney(f.principal)}). Check both amounts.`;
        break;
      case 'convert':
        req('safeId', 'Choose the SAFE to convert.');
        req('shareClassId', 'Choose the class the SAFE converts into.');
        if (!f.roundPricePerShare || parseErr.roundPricePerShare || Rational.from(f.roundPricePerShare || '0').le(0)) e.roundPricePerShare = 'Enter the round’s price per share, like 1.8456.';
        if (selSafe?.valuationCap && (!f.companyCapitalization || f.companyCapitalization === '0')) e.companyCapitalization = 'Enter the company capitalization in shares.';
        if (f.override && (!f.sharesOverride || f.sharesOverride === '0')) e.sharesOverride = 'Enter a whole number of shares, like 10,000.';
        break;
      case 'authorize_pool':
        req('poolClassId', 'Choose the option pool this grant comes from.'.replace('this grant comes from', 'to increase'));
        qty('Enter a whole number of shares, like 10,000.');
        break;
    }
    return e;
  });

  function serverErrFor(field: string): FieldError | undefined {
    return serverErrs.find((x) => x.pointer === `/${field}` && (x.severity ?? 'error') === 'error');
  }
  function errFor(field: string, alias?: string): string | null {
    const shown = touched[field] || submitted;
    if (shown && clientErrs[field]) return clientErrs[field] ?? null;
    const s = serverErrFor(alias ?? field);
    if (s && (shown || submitted || touched[field] !== undefined)) return fieldErrorText(s, { txType: type ?? undefined, className: classOf(f.shareClassId)?.name, holderName: nameOf(f.fromStakeholderId || f.stakeholderId), field: alias ?? field });
    return null;
  }
  const warnings = $derived(serverErrs.filter((x) => x.severity === 'warning'));
  const blur = (k: string) => () => (touched[k] = true);

  // ---------------------------------------------------------------- server dry-run (debounced 250 ms)
  let vTimer: ReturnType<typeof setTimeout> | null = null;
  let vToken = 0;
  $effect(() => {
    if (mode === 'view' || !type) return;
    const body = JSON.stringify(payload());
    untrack(() => {
      if (vTimer) clearTimeout(vTimer);
      vTimer = setTimeout(() => void validate(body), 250);
    });
  });
  async function validate(body: string) {
    const my = ++vToken;
    try {
      const res = await unwrap(
        api.POST('/companies/{companyId}/transactions/validate', {
          params: { path: { companyId: cid } },
          body: { transaction: JSON.parse(body) as Schemas['ValidateRequest']['transaction'], ...(mode === 'edit' && txid ? { replacesTransactionId: txid } : {}) },
        }),
      );
      if (my !== vToken) return;
      noteLedgerVersion(cid, res.ledgerVersion);
      // Only surface errors for fields the user has filled or touched (partial drafts are fine).
      serverErrs = res.errors.filter((x) => x.code !== 'required');
      dv = res.derived ?? {};
      impact = res.impact;
    } catch {
      /* dry-run is advisory; submit reports authoritative errors */
    }
  }

  // ---------------------------------------------------------------- dv read-only values
  const consideration = $derived(f.quantity && f.pricePerShare && !parseErr.pricePerShare ? Rational.from(f.pricePerShare).mul(f.quantity) : null);
  const conv = $derived.by(() => {
    if (type !== 'convert' || !selSafe || !f.roundPricePerShare || parseErr.roundPricePerShare) return null;
    const p = Rational.from(f.roundPricePerShare);
    if (p.le(0)) return null;
    const I = Rational.from(selSafe.principal);
    const K = f.companyCapitalization ? Rational.from(f.companyCapitalization) : null;
    const pc = selSafe.valuationCap && K && K.gt(0) ? Rational.from(selSafe.valuationCap).div(K) : null;
    const pd = selSafe.discount !== null ? p.mul(Rational.ONE.sub(selSafe.discount)) : null;
    let q = p;
    let term: 'cap' | 'discount' | 'round_price' = 'round_price';
    if (pc && (!pd || pc.le(pd))) {
      q = pc;
      term = 'cap';
    } else if (pd) {
      q = pd;
      term = selSafe.discount && Rational.from(selSafe.discount).gt(0) ? 'discount' : 'round_price';
    }
    return { q, term, shares: I.div(q).floor(), pc, pd };
  });
  const overrideDev = $derived.by(() => {
    if (!conv || !f.override || !f.sharesOverride) return null;
    const d = Rational.from(f.sharesOverride).sub(conv.shares).abs().div(conv.shares > 0n ? conv.shares : 1n);
    return d.gt('0.005') ? d : null;
  });
  const vestPreview = $derived.by(() => {
    if (type !== 'grant_options' || !f.quantity || clientErrs.vestingMonths || clientErrs.quantity || !f.vestingStartDate) return null;
    const terms = { quantity: BigInt(f.quantity), startDate: f.vestingStartDate, months: Number(f.vestingMonths), cliffMonths: Number(f.cliffMonths || 0), frequency: f.vestingFrequency as Frequency };
    const pts = vestingSchedule(terms).map((p) => ({ date: p.date, vested: Number(p.vested) }));
    const cliffPt = terms.cliffMonths > 0 ? pts[terms.cliffMonths] : null;
    const step = pts.find((p, i) => i > terms.cliffMonths && p.vested > (pts[i - 1]?.vested ?? 0));
    const per = step ? step.vested - (pts[pts.indexOf(step) - 1]?.vested ?? 0) : 0;
    const end = pts[pts.length - 1];
    const k = frequencyMonths[terms.frequency];
    return {
      pts,
      cliffDate: cliffPt?.date ?? null,
      text: cliffPt
        ? `${fmtShares(cliffPt.vested)} vest at cliff on ${fmtDate(cliffPt.date)}, then ${fmtShares(per)}/${k === 1 ? 'month' : k === 3 ? 'quarter' : 'year'} until ${fmtDate(end?.date)}.`
        : `${fmtShares(per)}/${k === 1 ? 'month' : k === 3 ? 'quarter' : 'year'} from ${fmtDate(f.vestingStartDate)} until ${fmtDate(end?.date)}.`,
    };
  });

  // Available-limit hint from the dry-run.
  const availHint = $derived.by(() => {
    const a = dv.available;
    if (!a) return null;
    const what: Record<string, string> = {
      authorized_remaining: 'shares still authorized',
      pool_available: 'options available in the pool',
      exercisable: 'options vested and unexercised',
      holdings: 'shares held',
      grant_outstanding: 'options outstanding on this grant',
      grant_unvested: 'unvested options on this grant',
    };
    return `${fmtShares(a.quantity)} ${what[a.kind] ?? 'available'} on ${fmtDate(a.asOf)}.`;
  });

  // ---------------------------------------------------------------- inline new stakeholder
  let newPerson = $state<{ name: string; kind: Schemas['StakeholderKind']; field: 'stakeholderId' | 'toStakeholderId' | 'fromStakeholderId' } | null>(null);
  let creatingPerson = $state(false);
  async function createPerson() {
    if (!newPerson || !newPerson.name.trim()) return;
    creatingPerson = true;
    try {
      const s = await unwrap(api.POST('/companies/{companyId}/stakeholders', { params: { path: { companyId: cid } }, body: { name: newPerson.name.trim(), kind: newPerson.kind } }));
      people.set([...(people.data ?? []), s].sort((a, b) => a.name.localeCompare(b.name)));
      f[newPerson.field] = s.id;
      toasts.success(`Added ${s.name}.`);
      newPerson = null;
    } catch (e) {
      toasts.error(e instanceof ApiError ? problemText(e) : 'Couldn’t add the stakeholder.');
    } finally {
      creatingPerson = false;
    }
  }
  const defaultKind = (): Schemas['StakeholderKind'] => (type === 'issue_safe' || type === 'convert' ? 'investor' : type === 'grant_options' ? 'employee' : 'founder');

  // ---------------------------------------------------------------- submit
  const errorList = $derived(Object.entries(clientErrs));
  async function submit() {
    if (!type) return;
    submitted = true;
    formAlert = null;
    if (errorList.length) {
      await tick();
      document.querySelector<HTMLElement>('[data-drawer-body] [aria-invalid="true"]')?.focus();
      return;
    }
    saving = true;
    try {
      const body = payload() as Schemas['TransactionInput'];
      let seq: number;
      let id: string;
      if (mode === 'edit' && txid) {
        const res = await unwrap(
          api.POST('/companies/{companyId}/transactions/{transactionId}/correction', {
            params: { path: { companyId: cid, transactionId: txid }, header: { 'If-Match': ifMatchLedger(cid) } },
            body: { reason: reason.trim().length >= 3 ? reason.trim() : 'Corrected', transaction: body },
          }),
        );
        noteLedgerVersion(cid, res.ledgerVersion);
        seq = res.created.seq;
        id = res.created.id;
        toasts.success(`Saved correction #${seq}. #${res.voided.seq} is now voided.`, [{ label: 'View', run: () => router.navigate(cpath(cid, `/ledger/${id}`)) }]);
      } else {
        const res = await unwrap(api.POST('/companies/{companyId}/transactions', { params: { path: { companyId: cid }, header: { 'If-Match': ifMatchLedger(cid) } }, body }));
        noteLedgerVersion(cid, res.ledgerVersion);
        seq = res.transaction.seq;
        id = res.transaction.id;
        const keep = { stakeholderId: f.stakeholderId, effectiveDate: f.effectiveDate };
        const t = type;
        toasts.success(`${txMeta(t).label} recorded as #${seq}.`, [
          { label: 'View', run: () => router.navigate(cpath(cid, `/ledger/${id}`)) },
          { label: 'Add another', run: () => router.navigate(cpath(cid, `/ledger/new?type=${t}&stakeholder=${keep.stakeholderId}&date=${keep.effectiveDate}`)) },
        ]);
      }
      session.afterLedgerWrite(cid);
      initial = JSON.stringify(f);
      ondone(seq, id);
    } catch (e) {
      if (!(e instanceof ApiError)) throw e;
      if (e.status === 412) {
        formAlert = problemText(e);
        if (e.problem?.currentVersion) noteLedgerVersion(cid, e.problem.currentVersion);
        session.afterLedgerWrite(cid);
        void validate(JSON.stringify(payload()));
      } else if (e.status === 422) {
        serverErrs = e.errors;
        const unknown = e.errors.filter((x) => !document.getElementById(`tx-${x.pointer.replace(/^\//, '')}`));
        formAlert = unknown.length ? unknown.map((x) => fieldErrorText(x, { txType: type ?? undefined })).join(' ') : null;
        await tick();
        document.querySelector<HTMLElement>('[data-drawer-body] [aria-invalid="true"]')?.focus();
      } else if (e.status === 409) {
        formAlert = e.code === 'ledger_invariant' ? `${e.problem?.detail ?? 'This change would make a later transaction impossible.'}${e.errors[0] ? ' ' + fieldErrorText(e.errors[0], { txType: type ?? undefined }) : ''}` : problemText(e);
        if (e.code === 'ledger_invariant') serverErrs = e.errors;
      } else formAlert = problemText(e);
    } finally {
      saving = false;
    }
  }

  // ---------------------------------------------------------------- void / duplicate / edit
  let voiding = $state(false);
  let voidReason = $state('');
  let voidTouched = $state(false);
  let voidErr = $state<string | null>(null);
  let voidBusy = $state(false);
  const voidValid = $derived(voidReason.trim().length >= 3 && voidReason.trim().length <= 500);
  const t = $derived(existing.data);
  const deps = $derived(t?.dependents ?? []);

  async function doVoid() {
    voidTouched = true;
    if (!t || !voidValid) return;
    voidBusy = true;
    voidErr = null;
    try {
      const res = await unwrap(
        api.POST('/companies/{companyId}/transactions/{transactionId}/void', {
          params: { path: { companyId: cid, transactionId: t.id }, header: { 'If-Match': ifMatchLedger(cid) } },
          body: { reason: voidReason.trim() },
        }),
      );
      noteLedgerVersion(cid, res.ledgerVersion);
      session.afterLedgerWrite(cid);
      const original = t.input;
      const seq = t.seq;
      voiding = false;
      toasts.push(`Voided #${seq}.`, {
        tone: 'success',
        timeout: 10000,
        actions: [
          {
            label: 'Undo',
            run: () =>
              void unwrap(api.POST('/companies/{companyId}/transactions', { params: { path: { companyId: cid }, header: { 'If-Match': ifMatchLedger(cid) } }, body: original })).then(
                (r) => {
                  noteLedgerVersion(cid, r.ledgerVersion);
                  session.afterLedgerWrite(cid);
                  toasts.success(`Restored as #${r.transaction.seq}.`);
                },
                (err: unknown) => toasts.error(err instanceof ApiError ? problemText(err) : 'Couldn’t restore the transaction.'),
              ),
          },
        ],
      });
      onclose();
    } catch (e) {
      voidErr = e instanceof ApiError ? problemText(e) : 'Couldn’t void the transaction.';
    } finally {
      voidBusy = false;
    }
  }
  function duplicate() {
    if (!t) return;
    void router.navigate(cpath(cid, `/ledger/new?type=${t.type}&source=${t.id}`));
  }

  // ---------------------------------------------------------------- type picker accelerators
  function onPickerKey(e: KeyboardEvent) {
    const n = Number(e.key);
    if (n >= 1 && n <= 8) {
      const m = TX_TYPES[n - 1];
      if (m) {
        e.preventDefault();
        pick(m.type);
      }
    }
  }
  function pick(tt: TxType) {
    type = tt;
    router.setQuery({ type: tt }, { replace: true });
  }

  const title = $derived(mode === 'new' ? (meta ? meta.label : 'Add transaction') : t ? `Transaction #${t.seq} · ${txMeta(t.type).label}` : 'Transaction');
  const submitLabel = $derived(
    mode === 'edit' ? 'Save correction' : type === 'cancel' ? `Cancel ${f.quantity ? fmtShares(f.quantity) + ' ' : ''}${f.target === 'options' ? 'options' : 'shares'}` : (meta?.submit ?? 'Record transaction'),
  );

  const grantOpts = $derived<ComboOption[]>(
    (grants.data ?? []).map((g) => ({ value: g.id, label: `${g.stakeholder.name} · ${fmtShares(g.quantity)} @ ${fmtPrice(g.strikePrice)}`, meta: `${fmtShares(g.exercisable)} exercisable` })),
  );
  const safeOpts = $derived<ComboOption[]>(
    (safes.data ?? []).map((s) => ({ value: s.id, label: `${s.stakeholder.name} · ${fmtMoney(s.principal)}`, meta: [s.valuationCap ? `cap ${fmtMoney(s.valuationCap)}` : '', s.discount ? `${fmtPct(s.discount, 0)} discount` : ''].filter(Boolean).join(' · ') })),
  );
  const holderClasses = $derived(
    (holderRow?.holdings ?? []).map((h) => ({ value: h.shareClassId, label: `${classOf(h.shareClassId)?.name ?? 'Class'} — holds ${fmtShares(h.shares)}` })),
  );
  const prereq = $derived.by(() => {
    if (mode !== 'new' || !type || loadingOptions) return null;
    if ((type === 'grant_options' || type === 'authorize_pool') && classes.data && poolClasses.length === 0) return 'pool';
    if (type === 'convert' && safes.data && safes.data.length === 0) return 'safe';
    if (type === 'issue_shares' && classes.data && nonPoolClasses.length === 0) return 'class';
    return null;
  });
  const describe = (input: Record<string, unknown>): [string, string][] => {
    const out: [string, string][] = [];
    const lab: Record<string, string> = {
      stakeholderId: 'Stakeholder',
      fromStakeholderId: 'From',
      toStakeholderId: 'To',
      shareClassId: 'Share class',
      poolClassId: 'Option pool',
      quantity: 'Quantity',
      pricePerShare: 'Price per share',
      strikePrice: 'Strike price',
      vestingStartDate: 'Vesting start',
      vestingMonths: 'Vesting period',
      cliffMonths: 'Cliff',
      vestingFrequency: 'Frequency',
      expirationDate: 'Expires',
      optionType: 'Option type',
      grantId: 'Grant',
      safeId: 'SAFE',
      principal: 'Principal',
      valuationCap: 'Valuation cap (post-money)',
      discount: 'Discount',
      roundPricePerShare: 'Round price per share',
      companyCapitalization: 'Company capitalization',
      sharesOverride: 'Shares (override)',
      certificateId: 'Certificate',
      reason: 'Reason',
      target: 'Cancels',
      returnToPool: 'Return to pool',
      repurchasePricePerShare: 'Repurchase price',
      note: 'Note',
      documentRef: 'Document',
    };
    for (const [k, v] of Object.entries(input)) {
      if (v === null || v === undefined || v === '' || k === 'type' || k === 'effectiveDate' || k === 'safeType') continue;
      let s = String(v);
      if (k.endsWith('StakeholderId') || k === 'stakeholderId') s = nameOf(String(v));
      else if (k === 'shareClassId' || k === 'poolClassId') s = classOf(String(v))?.name ?? '—';
      else if (k === 'quantity' || k === 'companyCapitalization' || k === 'sharesOverride') s = fmtShares(Number(v));
      else if (k.toLowerCase().includes('price')) s = fmtPrice(String(v));
      else if (k === 'principal' || k === 'valuationCap') s = fmtMoney(String(v));
      else if (k === 'discount') s = fmtPct(String(v), 0);
      else if (k === 'vestingMonths' || k === 'cliffMonths') s = `${v} months`;
      else if (k.endsWith('Date')) s = fmtDate(String(v));
      else if (k === 'grantId') s = `#${grants.data?.find((g) => g.id === v)?.seq ?? '—'}`;
      else if (k === 'returnToPool') s = v ? 'Yes' : 'No';
      out.push([lab[k] ?? k, s]);
    }
    return out;
  };
</script>

<Drawer {title} subtitle={mode === 'edit' ? 'Correction' : mode === 'new' && meta ? 'New ledger entry' : undefined} {dirty} {onclose} onsubmit={mode !== 'view' ? submit : undefined} wide={type === 'grant_options' && mode !== 'view'}>
  {#snippet banner()}
    {#if mode === 'edit' && t}
      {#if deps.length}
        <div class="px-5 pt-3">
          <Banner tone="danger" role="alert">This {txMeta(t.type).label.toLowerCase()} has {deps.length} later dependent transaction(s): {#each deps as d, i (d.transactionId)}{i ? ', ' : ''}<a class="font-semibold underline" href={cpath(cid, `/ledger/${d.transactionId}`)}>#{d.seq}</a>{/each}. Void or edit those first, then change this one.</Banner>
        </div>
      {:else}
        <div class="px-5 pt-3"><Banner tone="info">Saving creates a corrected entry and voids #{t.seq}. Both stay in the history.</Banner></div>
      {/if}
    {/if}
  {/snippet}

  {#if mode === 'new' && !type}
    <!-- Type picker -->
    <div role="listbox" tabindex="0" aria-label="Transaction type" class="grid gap-1 outline-none" onkeydown={onPickerKey}>
      <p class="mb-2 text-sm text-text-muted">What happened? Press <kbd class="kbd">1</kbd>–<kbd class="kbd">8</kbd> or pick one.</p>
      {#each TX_TYPES as m (m.type)}
        <button type="button" role="option" aria-selected="false" class="flex h-10 items-center gap-3 rounded-sm border border-border bg-surface px-3 text-left text-sm font-medium hover:border-border-strong hover:bg-surface-hover" onclick={() => pick(m.type)}>
          <kbd class="kbd">{m.accel}</kbd>{m.label}
        </button>
      {/each}
    </div>
  {:else if mode === 'view'}
    {#if existing.loading}
      <div class="space-y-3"><Skeleton h="16px" w="60%" />{#each [0, 1, 2, 3, 4] as i (i)}<Skeleton h="14px" />{/each}</div>
    {:else if existing.error}
      <Banner tone="danger" role="alert">{existing.error.status === 404 ? 'This transaction doesn’t exist.' : problemText(existing.error)}</Banner>
    {:else if t}
      {#if t.status === 'voided'}
        <Banner tone="warn">Voided on {fmtTimestamp(t.voidedAt)} by {t.voidedBy?.displayName ?? '—'}: “{t.voidReason}”.</Banner>
      {/if}
      {#if t.replacesTransactionId}
        <p class="mt-2 text-sm text-text-muted">Replaces <a class="font-semibold text-accent" href={cpath(cid, `/ledger/${t.replacesTransactionId}`)}>an earlier entry</a> · {t.history.length} version{t.history.length === 1 ? '' : 's'}</p>
      {/if}
      <dl class="mt-2 grid grid-cols-[max-content_1fr] gap-x-6 gap-y-2 text-sm">
        <dt class="text-text-muted">Effective date</dt><dd class="num">{fmtDate(t.effectiveDate)}</dd>
        <dt class="text-text-muted">Type</dt><dd>{txMeta(t.type).label}</dd>
        {#each describe(t.input as Record<string, unknown>) as [k, v] (k)}<dt class="text-text-muted">{k}</dt><dd class="num break-words">{v}</dd>{/each}
        {#if t.derived.amount}<dt class="text-text-muted">Amount</dt><dd><Num value={fmtMoney(t.derived.amount, { dp: 2 })} id="tx:{t.id}:consideration" context="transaction amount" /></dd>{/if}
        {#if t.derived.conversionPrice}<dt class="text-text-muted">Conversion price</dt><dd><Num value={fmtPrice(t.derived.conversionPrice)} id="tx:{t.id}:conversionPrice" context="conversion price" /> <span class="tag">{t.derived.conversionTerm}</span></dd>{/if}
        {#if t.derived.sharesIssued}<dt class="text-text-muted">Shares issued</dt><dd><Num value={fmtShares(t.derived.sharesIssued)} id="tx:{t.id}:shares" context="shares issued" /></dd>{/if}
        <dt class="text-text-muted">Effect</dt><dd class="num">{t.derived.quantityDelta > 0 ? '+' : ''}{fmtShares(t.derived.quantityDelta)}</dd>
      </dl>
      <p class="mt-5 border-t border-border pt-3 text-xs text-text-muted">#{t.seq} · Recorded {fmtTimestamp(t.createdAt)} by {t.createdBy.displayName}{t.importId ? ' · imported' : ''}</p>
      {#if t.history.length > 1}
        <h3 class="caps-label mt-4">History</h3>
        <ol class="mt-1 space-y-1 text-xs">
          {#each t.history as h (h.transactionId)}
            <li><span class="num">#{h.seq}</span> · {h.status} · {fmtTimestamp(h.createdAt)} by {h.createdBy.displayName}{#if h.changedFields.length} — changed {h.changedFields.map((c) => c.field).join(', ')}{/if}</li>
          {/each}
        </ol>
      {/if}
      {#if deps.length}
        <p class="mt-3 text-xs text-text-muted">Later transactions depend on this one: {#each deps as d, i (d.transactionId)}{i ? ', ' : ''}<a class="text-accent" href={cpath(cid, `/ledger/${d.transactionId}`)}>#{d.seq}</a>{/each}.</p>
      {/if}
    {/if}
  {:else if prereq}
    <div class="py-6 text-center">
      {#if prereq === 'pool'}
        <p class="text-sm">There’s no option pool yet. Create a pool share class first.</p>
        <div class="mt-3"><Button variant="primary" href={cpath(cid, '/classes/new?kind=option_pool')}>Create option pool</Button></div>
      {:else if prereq === 'safe'}
        <p class="text-sm">No outstanding SAFEs to convert.</p>
        <div class="mt-3"><Button variant="primary" onclick={() => pick('issue_safe')}>Issue SAFE</Button></div>
      {:else}
        <p class="text-sm">There’s no share class to issue from. Create Common first.</p>
        <div class="mt-3"><Button variant="primary" href={cpath(cid, '/classes/new')}>Create a share class</Button></div>
      {/if}
    </div>
  {:else}
    <form class="grid gap-4" novalidate onsubmit={(e) => (e.preventDefault(), submit())} aria-busy={loadingOptions}>
      {#if formAlert}
        <div class="banner banner-danger" role="alert"><TriangleAlert size={16} strokeWidth={1.6} class="mt-0.5 shrink-0 text-danger" aria-hidden="true" /><p class="text-sm">{formAlert}</p></div>
      {/if}
      {#if submitted && errorList.length}
        <div class="banner banner-danger" role="alert">
          <TriangleAlert size={16} strokeWidth={1.6} class="mt-0.5 shrink-0 text-danger" aria-hidden="true" />
          <div class="text-sm">
            <p class="font-semibold">Fix {errorList.length} field{errorList.length === 1 ? '' : 's'} to continue</p>
            <ul class="mt-1 list-disc pl-4">
              {#each errorList as [k, msg] (k)}<li><a class="underline" href="#tx-{k}" onclick={(e) => (e.preventDefault(), document.getElementById(`tx-${k}`)?.focus())}>{msg}</a></li>{/each}
            </ul>
          </div>
        </div>
      {/if}
      {#if type === 'convert'}<Banner tone="info">Converting as part of a round? Model it in Rounds first, then use the numbers here.</Banner>{/if}

      <p class="caps-label">Details</p>
      {#if type === 'issue_shares' || type === 'grant_options' || type === 'issue_safe'}
        <Combobox
          id="tx-stakeholderId"
          label={type === 'issue_safe' ? 'Investor' : 'Stakeholder'}
          required
          bind:value={f.stakeholderId}
          options={personOpts}
          loading={people.loading}
          error={errFor('stakeholderId')}
          createLabel={(s) => `+ New stakeholder “${s}”`}
          oncreate={(s) => (newPerson = { name: s, kind: defaultKind(), field: 'stakeholderId' })}
          onchange={() => (touched.stakeholderId = true)}
        />
      {/if}
      {#if newPerson}
        <div class="grid grid-cols-[1fr_9rem_auto] items-end gap-2 rounded-md border border-dashed border-border-strong p-3">
          <TextInput id="np-name" label="New stakeholder name" bind:value={newPerson.name} />
          <Select id="np-kind" label="Type" bind:value={newPerson.kind} options={Object.entries(KIND_LABEL).map(([v, l]) => ({ value: v, label: l }))} />
          <div class="flex gap-1"><Button size="md" variant="primary" loading={creatingPerson} onclick={createPerson}>Add</Button><Button variant="ghost" onclick={() => (newPerson = null)}>Cancel</Button></div>
        </div>
      {/if}

      {#if type === 'issue_shares'}
        <Select id="tx-shareClassId" label="Share class" required bind:value={f.shareClassId} placeholder="Choose a class" options={nonPoolClasses.map((c) => ({ value: c.id, label: c.name }))} error={errFor('shareClassId')} onblur={blur('shareClassId')} />
        <div class="grid grid-cols-2 gap-3">
          <NumberInput id="tx-quantity" label="Quantity" kind="shares" suffix="shares" required bind:value={f.quantity} bind:parseError={parseErr.quantity} error={errFor('quantity')} hint={availHint} onblur={blur('quantity')} />
          <NumberInput id="tx-pricePerShare" label="Price per share" kind="price" bind:value={f.pricePerShare} bind:parseError={parseErr.pricePerShare} error={errFor('pricePerShare')} required={classOf(f.shareClassId)?.kind === 'preferred'} onblur={blur('pricePerShare')} />
        </div>
        <p class="flex justify-between text-sm"><span class="text-text-muted">Consideration</span><span class="num">{consideration ? fmtMoney(consideration, { dp: 2 }) : '—'}</span></p>
        <TextInput id="tx-certificateId" label="Certificate ID" bind:value={f.certificateId} error={errFor('certificateId')} hint="Optional. Unique within the company." />
      {:else if type === 'grant_options'}
        <div class="grid grid-cols-2 gap-3">
          <Select id="tx-poolClassId" label="Option pool" required bind:value={f.poolClassId} options={poolClasses.map((c) => ({ value: c.id, label: c.name }))} error={errFor('poolClassId')} hint={cap.data?.pools.find((p) => p.shareClassId === f.poolClassId) ? `${fmtShares(cap.data.pools.find((p) => p.shareClassId === f.poolClassId)?.available ?? 0)} available` : null} />
          <NumberInput id="tx-quantity" label="Quantity" kind="shares" suffix="options" required bind:value={f.quantity} bind:parseError={parseErr.quantity} error={errFor('quantity')} onblur={blur('quantity')} />
        </div>
        <div class="grid grid-cols-2 gap-3">
          <NumberInput id="tx-strikePrice" label="Strike price" kind="price" required bind:value={f.strikePrice} bind:parseError={parseErr.strikePrice} error={errFor('strikePrice')} onblur={blur('strikePrice')} />
          <div>
            <span class="field-label" id="opt-type-l">Option type</span>
            <Segmented label="Option type" bind:value={f.optionType} options={[{ value: 'iso', label: 'ISO' }, { value: 'nso', label: 'NSO' }]} />
          </div>
        </div>
        <p class="caps-label mt-1">Vesting</p>
        <div class="grid grid-cols-3 gap-3">
          <TextInput id="tx-vestingStartDate" label="Vesting start" type="date" required bind:value={f.vestingStartDate} error={errFor('vestingStartDate')} onchange={() => (datesTouched.vestingStart = true)} />
          <NumberInput id="tx-vestingMonths" label="Period" kind="months" required bind:value={f.vestingMonths} error={errFor('vestingMonths')} onblur={blur('vestingMonths')} />
          <NumberInput id="tx-cliffMonths" label="Cliff" kind="months" bind:value={f.cliffMonths} error={errFor('cliffMonths')} onblur={blur('cliffMonths')} />
        </div>
        <div class="grid grid-cols-[1fr_auto] items-start gap-3">
          <div>
            <span class="field-label">Vesting frequency</span>
            <Segmented label="Vesting frequency" bind:value={f.vestingFrequency} options={[{ value: 'monthly', label: 'Monthly' }, { value: 'quarterly', label: 'Quarterly' }, { value: 'annually', label: 'Annually' }]} />
            {#if errFor('vestingFrequency')}<p class="field-error" id="tx-vestingFrequency">{errFor('vestingFrequency')}</p>{/if}
          </div>
          <TextInput id="tx-expirationDate" label="Expiration" type="date" bind:value={f.expirationDate} error={errFor('expirationDate')} onchange={() => (datesTouched.expiration = true)} />
        </div>
        {#if vestPreview}
          <div class="rounded-md border border-border bg-surface p-3">
            <p class="text-sm">{vestPreview.text}</p>
            <div class="mt-2"><VestingChart points={vestPreview.pts} total={Number(f.quantity)} today={today} cliffDate={vestPreview.cliffDate} label="Vesting preview: {vestPreview.text}" height={120} compact /></div>
          </div>
        {/if}
      {:else if type === 'exercise'}
        <Combobox id="tx-grantId" label="Grant" required bind:value={f.grantId} options={grantOpts} loading={grants.loading} error={errFor('grantId')} onchange={() => (touched.grantId = true)} />
        <NumberInput id="tx-quantity" label="Quantity" kind="shares" suffix="options" required bind:value={f.quantity} bind:parseError={parseErr.quantity} error={errFor('quantity')} hint={selGrant ? `${fmtShares(selGrant.exercisable)} vested and unexercised today.` : availHint} onblur={blur('quantity')} />
        {#if selGrant}
          <dl class="grid grid-cols-2 gap-2 text-sm">
            <dt class="text-text-muted">Resulting class</dt><dd class="text-right">{selGrant.underlyingClass.name}</dd>
            <dt class="text-text-muted">Strike / total exercise price</dt><dd class="num text-right">{fmtPrice(selGrant.strikePrice)} · {f.quantity ? fmtMoney(Rational.from(selGrant.strikePrice).mul(f.quantity), { dp: 2 }) : '—'}</dd>
          </dl>
          <p class="text-xs text-text-muted"><Num value="Explain vested" id="grant:{selGrant.id}:{f.effectiveDate}:exercisable" context="vested options" /></p>
        {/if}
      {:else if type === 'transfer'}
        <Combobox id="tx-fromStakeholderId" label="From" required bind:value={f.fromStakeholderId} options={personOpts.filter((o) => cap.data?.stakeholders.some((r) => r.stakeholderId === o.value && r.osShares > 0) ?? true)} error={errFor('fromStakeholderId')} onchange={() => (touched.fromStakeholderId = true)} />
        <Select id="tx-shareClassId" label="Share class" required bind:value={f.shareClassId} placeholder={f.fromStakeholderId ? 'Choose a class' : 'Choose who is transferring first'} options={holderClasses} error={errFor('shareClassId')} />
        <NumberInput id="tx-quantity" label="Quantity" kind="shares" suffix="shares" required bind:value={f.quantity} bind:parseError={parseErr.quantity} error={errFor('quantity')} hint={availHint} onblur={blur('quantity')} />
        <Combobox id="tx-toStakeholderId" label="To" required bind:value={f.toStakeholderId} options={personOpts} error={errFor('toStakeholderId')} createLabel={(s) => `+ New stakeholder “${s}”`} oncreate={(s) => (newPerson = { name: s, kind: 'investor', field: 'toStakeholderId' })} onchange={() => (touched.toStakeholderId = true)} />
        <NumberInput id="tx-pricePerShare" label="Price per share" kind="price" bind:value={f.pricePerShare} bind:parseError={parseErr.pricePerShare} error={errFor('pricePerShare')} hint="Optional." />
      {:else if type === 'cancel'}
        <div>
          <span class="field-label">What to cancel</span>
          <Segmented label="What to cancel" bind:value={f.target} options={[{ value: 'options', label: 'Options from a grant' }, { value: 'shares', label: 'Issued shares (repurchase)' }]} />
        </div>
        {#if f.target === 'options'}
          <Combobox id="tx-grantId" label="Grant" required bind:value={f.grantId} options={grantOpts} error={errFor('grantId')} onchange={() => (touched.grantId = true)} />
        {:else}
          <Combobox id="tx-stakeholderId" label="Holder" required bind:value={f.stakeholderId} options={personOpts} error={errFor('stakeholderId')} />
          <Select id="tx-shareClassId" label="Share class" required bind:value={f.shareClassId} placeholder="Choose the holding" options={holderClasses} error={errFor('shareClassId')} />
        {/if}
        <NumberInput id="tx-quantity" label="Quantity" kind="shares" required bind:value={f.quantity} bind:parseError={parseErr.quantity} error={errFor('quantity')} onblur={blur('quantity')} />
        {#if f.target === 'options' && selGrant}
          <div class="-mt-2 flex gap-2">
            <Button size="sm" variant="secondary" onclick={() => (f.quantity = String(selGrant?.unvested ?? 0))}>All unvested ({fmtShares(selGrant.unvested)})</Button>
            <Button size="sm" variant="secondary" onclick={() => (f.quantity = String(selGrant?.outstanding ?? 0))}>All outstanding ({fmtShares(selGrant.outstanding)})</Button>
          </div>
          <Checkbox id="tx-returnToPool" label="Return to pool" bind:checked={f.returnToPool} hint="Cancelled options become available for new grants." />
        {/if}
        <Select id="tx-reason" label="Reason" required bind:value={f.reason} placeholder="Choose a reason" options={[{ value: 'termination', label: 'Termination' }, { value: 'repurchase', label: 'Repurchase' }, { value: 'forfeiture', label: 'Forfeiture' }, { value: 'correction', label: 'Correction' }, { value: 'other', label: 'Other' }]} error={errFor('reason')} onblur={blur('reason')} />
        {#if f.target === 'shares'}<NumberInput id="tx-repurchasePricePerShare" label="Repurchase price per share" kind="price" bind:value={f.repurchasePricePerShare} bind:parseError={parseErr.repurchasePricePerShare} error={errFor('repurchasePricePerShare')} />{/if}
      {:else if type === 'issue_safe'}
        <NumberInput id="tx-principal" label="Principal" kind="money" required bind:value={f.principal} bind:parseError={parseErr.principal} error={errFor('principal')} onblur={blur('principal')} />
        <div>
          <span class="field-label">SAFE type</span>
          <div class="seg" role="radiogroup" aria-label="SAFE type">
            <button type="button" role="radio" aria-checked="true">Post-money</button>
            <button type="button" role="radio" aria-checked="false" aria-disabled="true" class="cursor-not-allowed opacity-45" title="Coming later">Pre-money</button>
          </div>
        </div>
        <div class="grid grid-cols-2 gap-3">
          <NumberInput id="tx-valuationCap" label="Valuation cap (post-money)" kind="money" bind:value={f.valuationCap} bind:parseError={parseErr.valuationCap} error={errFor('valuationCap')} onblur={blur('valuationCap')} />
          <NumberInput id="tx-discountPct" label="Discount" kind="percent" bind:value={f.discountPct} bind:parseError={parseErr.discountPct} error={errFor('discountPct', 'discount')} onblur={blur('discountPct')} />
        </div>
      {:else if type === 'convert'}
        <Combobox id="tx-safeId" label="SAFE" required bind:value={f.safeId} options={safeOpts} error={errFor('safeId')} onchange={() => (touched.safeId = true)} />
        <Select id="tx-shareClassId" label="Into share class" required bind:value={f.shareClassId} placeholder="Choose a preferred class" options={prefClasses.map((c) => ({ value: c.id, label: c.name }))} error={errFor('shareClassId')} />
        <div class="grid grid-cols-2 gap-3">
          <NumberInput id="tx-roundPricePerShare" label="Round price per share" kind="price" required bind:value={f.roundPricePerShare} bind:parseError={parseErr.roundPricePerShare} error={errFor('roundPricePerShare')} onblur={blur('roundPricePerShare')} />
          <NumberInput
            id="tx-companyCapitalization"
            label="Company capitalization"
            kind="shares"
            suffix="shares"
            required={!!selSafe?.valuationCap}
            bind:value={f.companyCapitalization}
            error={errFor('companyCapitalization')}
            onblur={blur('companyCapitalization')}
            hint="Per the SAFE definition, usually FD shares immediately before conversion including all converting SAFEs and the pool."
          />
        </div>
        <dl class="grid grid-cols-2 gap-2 rounded-md border border-border bg-surface p-3 text-sm">
          <dt class="text-text-muted">Conversion price</dt>
          <dd class="num text-right">{#if conv}{fmtPrice(conv.q)} <span class="tag">{conv.term === 'round_price' ? 'round price' : conv.term}</span>{:else}—{/if}</dd>
          <dt class="text-text-muted">Shares issued</dt>
          <dd class="num text-right">{conv ? fmtShares(conv.shares) : '—'}</dd>
          <dd class="col-span-2 text-xs text-text-muted">min(cap ÷ capitalization, round price × (1 − discount)). Rounded down to whole shares.</dd>
        </dl>
        <Checkbox id="tx-override" label="Enter shares from the closing documents" bind:checked={f.override} />
        {#if f.override}
          <NumberInput
            id="tx-sharesOverride"
            label="Shares (from closing documents)"
            kind="shares"
            bind:value={f.sharesOverride}
            error={errFor('sharesOverride')}
            warning={overrideDev && conv ? `This differs from the computed ${fmtShares(conv.shares)} shares by ${overrideDev.mul(100).toFixed(2)}%. Double-check the conversion terms.` : null}
          />
        {/if}
      {:else if type === 'authorize_pool'}
        <Select id="tx-poolClassId" label="Option pool" required bind:value={f.poolClassId} options={poolClasses.map((c) => ({ value: c.id, label: c.name }))} error={errFor('poolClassId')} />
        <NumberInput id="tx-quantity" label="Shares added to the pool" kind="shares" suffix="shares" required bind:value={f.quantity} bind:parseError={parseErr.quantity} error={errFor('quantity')} onblur={blur('quantity')} hint={cap.data?.pools[0] ? `Currently ${fmtShares(cap.data.pools[0].reserved)} reserved, ${fmtShares(cap.data.pools[0].available)} available.` : null} />
      {/if}

      {#each warnings.filter((w) => w.code !== 'conversion_override_deviation') as w (w.code + w.pointer)}
        <p class="field-warn"><TriangleAlert size={14} strokeWidth={1.6} class="shrink-0" aria-hidden="true" />{fieldErrorText(w, { txType: type ?? undefined })}</p>
      {/each}

      <p class="caps-label mt-1">Record</p>
      <TextInput id="tx-effectiveDate" label={type === 'grant_options' ? 'Grant date' : 'Effective date'} type="date" required bind:value={f.effectiveDate} max={today} error={errFor('effectiveDate')} onblur={blur('effectiveDate')} />
      <div class="grid grid-cols-2 gap-3">
        <TextInput id="tx-documentRef" label="Document reference" bind:value={f.documentRef} error={errFor('documentRef')} placeholder="Board consent id or URL" />
        <TextInput id="tx-note" label="Note" bind:value={f.note} error={errFor('note')} />
      </div>
      {#if mode === 'edit'}<TextInput id="tx-reason-c" label="Correction reason" bind:value={reason} hint="Kept in the history of both entries." />{/if}

      <div class="rounded-md border border-border bg-surface px-3 py-2.5 text-sm" aria-live="polite">
        <p class="caps-label">Impact</p>
        {#if impact}
          <p class="mt-1">
            After this: {nameOf(impact.stakeholderId)} holds <span class="num">{fmtShares(impact.sharesAfter)}</span> {classOf(impact.shareClassId)?.name ?? ''} shares (<span class="num">{fmtPct(impact.fdPctAfter)}</span> FD, <span class="num">{fmtPts(impact.deltaPp)}</span>).{#if impact.poolAvailableAfter !== null && impact.poolAvailableAfter !== undefined}
              Pool available: <span class="num">{fmtShares(impact.poolAvailableAfter)}</span>.{/if}
          </p>
        {:else}
          <p class="mt-1 text-text-muted">Fill in the details to preview the effect on the cap table.</p>
        {/if}
      </div>
    </form>
  {/if}

  {#snippet footer()}
    {#if mode === 'view' && t}
      {#if t.status === 'active'}
        <Button variant="danger" icon={Ban} class="mr-auto" onclick={() => ((voiding = true), (voidReason = ''), (voidTouched = false))}>Void…</Button>
      {/if}
      <Button icon={Copy} onclick={duplicate}>Duplicate</Button>
      {#if t.status === 'active'}<Button variant="primary" icon={Pencil} onclick={() => (mode = 'edit')}>Edit</Button>{/if}
    {:else if mode === 'new' && !type}
      <Button onclick={onclose}>Cancel</Button>
    {:else if !prereq}
      <Button onclick={() => (mode === 'edit' ? (mode = 'view') : onclose())}>Cancel</Button>
      <Button
        variant={type === 'cancel' ? 'danger' : 'primary'}
        type="submit"
        loading={saving}
        loadingLabel="Saving…"
        disabledReason={mode === 'edit' && deps.length ? 'Void or edit the dependent transactions first' : null}
        kbd="⌘↵"
        onclick={submit}>{submitLabel}</Button
      >
    {/if}
  {/snippet}
</Drawer>

{#if voiding && t}
  <Modal title="Void transaction #{t.seq}?" alert onclose={() => (voiding = false)} initialFocus="[data-cancel]">
    <p>It stays in the ledger, struck through, and stops counting toward the cap table. This can’t be undone, but you can record a new transaction.</p>
    {#if deps.length}
      <div class="mt-3"><Banner tone="danger" role="alert">This {txMeta(t.type).label.toLowerCase()} has {deps.length} later dependent transaction(s): {deps.map((d) => `#${d.seq}`).join(', ')}. Void or edit those first, then change this one.</Banner></div>
    {/if}
    <div class="mt-3 text-text">
      <TextInput
        id="void-reason"
        label="Reason"
        required
        bind:value={voidReason}
        error={(voidTouched && !voidValid ? 'Enter a reason of at least 3 characters so the history explains the change.' : null) ?? voidErr}
        onblur={() => (voidTouched = true)}
      />
    </div>
    {#snippet actions()}
      <Button data-cancel onclick={() => (voiding = false)}>Cancel</Button>
      <Button variant="danger" loading={voidBusy} loadingLabel="Voiding…" disabledReason={deps.length ? 'Later transactions depend on this one' : null} onclick={doVoid}>Void transaction</Button>
    {/snippet}
  </Modal>
{/if}
