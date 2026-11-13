/**
 * UX copy for API error codes (flows.md). The UI renders its own copy from `code` + `params`;
 * `message` is the English fallback the server sends.
 */
import type { ApiError, FieldError } from './client';
import { fmtDate, fmtMoney, fmtShares } from '../format';

type Params = Record<string, unknown>;

function p(params: Params | undefined, k: string): string {
  const v = params?.[k];
  return v === undefined || v === null ? '' : String(v);
}
function shares(params: Params | undefined, k: string): string {
  const v = params?.[k];
  return typeof v === 'number' || typeof v === 'string' ? fmtShares(v) : '';
}
function date(params: Params | undefined, k = 'date'): string {
  return fmtDate(p(params, k));
}

export interface CopyContext {
  /** Transaction type, to pick the right noun. */
  txType?: string;
  className?: string;
  holderName?: string;
  field?: string;
}

/** Field-level copy from code + params. */
export function fieldErrorText(e: FieldError, ctx: CopyContext = {}): string {
  const pr = e.params as Params | undefined;
  const field = ctx.field ?? e.pointer.replace(/^\//, '');
  switch (e.code) {
    case 'required':
      return requiredCopy(field, ctx.txType) ?? e.message;
    case 'future_date':
      return 'The date can’t be in the future. Ledger entries record what already happened — use the round modeler for what-ifs.';
    case 'before_incorporation':
      return `The date can’t be before the incorporation date (${date(pr)}).`;
    case 'exceeds_authorized':
      return `Only ${shares(pr, 'available')} ${ctx.className ?? p(pr, 'className') ?? ''} shares are still authorized on ${date(pr)}. Reduce the quantity or raise the class’s authorized shares.`.replace(/  +/g, ' ');
    case 'exceeds_pool_available':
      return `The pool has only ${shares(pr, 'available')} options available on ${date(pr)}. Reduce the grant or top up the pool.`;
    case 'exceeds_vested':
      return `Only ${shares(pr, 'available')} options are vested and unexercised on ${date(pr)}. Reduce the quantity.`;
    case 'exceeds_holdings':
      return `${ctx.holderName ?? p(pr, 'holder') ?? 'This holder'} holds only ${shares(pr, 'available')} ${ctx.className ?? p(pr, 'className')} shares on ${date(pr)}. Reduce the quantity.`.replace(/  +/g, ' ');
    case 'exceeds_outstanding':
      return `Only ${shares(pr, 'available')} options are still outstanding on this grant. Reduce the quantity.`;
    case 'grant_expired':
      return `This grant expired on ${date(pr, 'expirationDate') !== '—' ? date(pr, 'expirationDate') : date(pr)}. Expired options can’t be exercised.`;
    case 'safe_already_converted':
      return `This SAFE was already converted in transaction #${p(pr, 'seq')}.`;
    case 'same_stakeholder':
      return 'A transfer needs two different stakeholders.';
    case 'safe_terms_missing':
      return 'Add a valuation cap, a discount, or both. An uncapped SAFE with no discount converts at the round price — if that’s intended, set Discount to 0.';
    case 'cap_below_principal':
      return `The valuation cap (${fmtMoney(p(pr, 'cap') || null)}) is lower than the investment (${fmtMoney(p(pr, 'principal') || null)}). Check both amounts.`;
    case 'vesting_frequency_mismatch':
      return `A ${p(pr, 'period')}-month period doesn’t divide evenly into ${p(pr, 'frequency')} installments. Use a period that’s a multiple of ${p(pr, 'k')} months.`;
    case 'cliff_exceeds_period':
      return `The cliff can’t be longer than the vesting period (${p(pr, 'period')} months).`;
    case 'vesting_start_too_early':
      return 'Vesting start can be at most 1 year before the grant date.';
    case 'expiration_before_grant':
      return 'Expiration must be after the grant date.';
    case 'certificate_taken':
      return `Certificate ${p(pr, 'certificateId')} is already used by transaction #${p(pr, 'seq')}. Use a different ID.`;
    case 'name_taken':
      return `The name “${p(pr, 'name')}” is already used. Use a different name.`;
    case 'external_id_taken':
      return `External ID ${p(pr, 'externalId')} is already used by ${p(pr, 'name')}.`;
    case 'authorized_below_issued':
      return `${p(pr, 'className') || 'This class'} already has ${shares(pr, 'issued')} shares issued. Authorized can’t be lower.`;
    case 'participation_cap_too_low':
      return `Enter a cap greater than the liquidation multiple (${p(pr, 'multiple')}×), like 3.`;
    case 'currency_locked':
      return 'Currency is locked because the ledger has priced transactions.';
    case 'duplicate_investor':
      return `${p(pr, 'name')} is listed twice. Combine the amounts into one row.`;
    case 'pool_target_infeasible':
      return 'These inputs can’t balance: the pool target plus new investors would exceed 100% of the company. Lower the pool target or the raise.';
    case 'expenses_exceed_exit_value':
      return `Expenses can’t be larger than the exit value (${fmtMoney(p(pr, 'exitValue') || null)}).`;
    case 'conversion_override_deviation':
      return `This differs from the computed ${shares(pr, 'computedShares')} shares by ${p(pr, 'pct')}%. Double-check the conversion terms.`;
    case 'too_long':
      return e.message;
    default:
      return e.message;
  }
}

function requiredCopy(field: string, txType?: string): string | null {
  const byField: Record<string, string> = {
    effectiveDate: 'Enter a date, like 2026-11-12.',
    shareClassId: txType === 'transfer' ? 'Choose the class being transferred.' : txType === 'convert' ? 'Choose the class the SAFE converts into.' : 'Choose a share class.',
    quantity: txType === 'grant_options' ? 'Enter a whole number of options, like 25,000.' : txType === 'exercise' ? 'Enter a whole number of options to exercise.' : 'Enter a whole number of shares, like 10,000.',
    stakeholderId:
      txType === 'grant_options'
        ? 'Choose who receives the grant.'
        : txType === 'issue_safe'
          ? 'Choose the investor.'
          : txType === 'cancel'
            ? 'Choose the holding to cancel.'
            : 'Choose who receives the shares.',
    poolClassId: 'Choose the option pool this grant comes from.',
    strikePrice: 'Enter the strike price per share, like 0.42.',
    vestingStartDate: 'Enter the vesting start date.',
    vestingMonths: 'Enter the total vesting period in months, between 1 and 120.',
    grantId: txType === 'cancel' ? 'Choose the grant to cancel.' : 'Choose the grant being exercised.',
    fromStakeholderId: 'Choose who is transferring shares.',
    toStakeholderId: 'Choose who receives the shares.',
    reason: 'Choose a reason.',
    principal: 'Enter the investment amount, like 500,000.',
    safeId: 'Choose the SAFE to convert.',
    roundPricePerShare: 'Enter the round’s price per share, like 1.8456.',
    companyCapitalization: 'Enter the company capitalization in shares.',
    pricePerShare: 'Enter the price paid per share, like 1.2345.',
    name: 'Enter a name.',
  };
  return byField[field] ?? null;
}

/** Form-level copy for a whole ApiError. */
export function problemText(err: ApiError, what = 'this'): string {
  switch (err.code) {
    case 'network':
      return 'Can’t reach the Tranche server. Check that the API container is running, then try again.';
    case 'ledger_conflict': {
      const seqs = (err.problem?.newTransactions ?? []).map((t) => `#${t.seq}`).join(', ');
      return `The ledger changed while you were editing${seqs ? ` (${seqs} was added)` : ''}. Review the updated limits and submit again.`;
    }
    case 'scenario_conflict':
      return 'Someone saved this scenario while you were editing. Reload it to see their changes, then apply yours again.';
    case 'precondition_required':
      return 'The app sent this change without the ledger version it was based on. Reload the page and try again.';
    case 'void_has_dependents': {
      const deps = err.problem?.dependents ?? [];
      return `This transaction has ${deps.length} later dependent transaction(s): ${deps.map((d) => `#${d.seq}`).join(', ')}. Void or edit those first, then change this one.`;
    }
    case 'ledger_invariant':
      return err.problem?.detail ?? 'This change would make a later transaction impossible.';
    case 'forbidden':
      return 'Your role can’t do this. Ask an admin.';
    case 'csrf_rejected':
      return 'The server rejected the request origin. Check TRANCHE_PUBLIC_URL matches the address you use.';
    case 'not_found':
      return `We couldn’t find ${what}.`;
    case 'rate_limited':
      return `Too many attempts. Wait ${err.retryAfter ?? 60} seconds and try again.`;
    default:
      return err.problem?.detail ?? err.problem?.title ?? err.message;
  }
}
