/** Plain-language summary of class terms (F9), e.g. "Paid first. Gets 1.0× its $2,000,000 back…". */
import type { Schemas } from '../api/client';
import { fmtMoney, fmtMultiple } from '../format';
import { Rational } from '../engine/rational';

type Terms = Pick<Schemas['ShareClass'], 'kind' | 'seniority' | 'liquidationMultiple' | 'participation' | 'participationCapMultiple' | 'conversionRatio'> & {
  stats?: { liquidationPreference: string };
};

export function classSummary(c: Terms, lp?: string | null): string {
  if (c.kind === 'common') return 'Common stock. Shares in whatever remains after preferences.';
  if (c.kind === 'option_pool') return 'Reserve for option grants. Sized by dated pool authorizations in the ledger.';
  const rank = c.seniority ?? 1;
  const order = rank === 1 ? 'Paid first.' : `Paid after seniority ${rank - 1}.`;
  const m = fmtMultiple(c.liquidationMultiple ?? '1');
  const amount = lp ?? c.stats?.liquidationPreference;
  const back = amount && Rational.from(amount).gt(0) ? `Gets ${m} its ${fmtMoney(amount)} back` : `Gets ${m} its investment back`;
  const ratio = c.conversionRatio && !Rational.from(c.conversionRatio).eq(1) ? ` at ${Rational.from(c.conversionRatio).toFixed(2)} common per share` : '';
  switch (c.participation) {
    case 'full':
      return `${order} ${back}, then shares in the rest with common.`;
    case 'capped':
      return `${order} ${back}, then shares in the rest with common up to ${fmtMultiple(c.participationCapMultiple ?? '0')} total, or converts to common${ratio} if that pays more.`;
    default:
      return `${order} ${back}, or converts to common${ratio} if that pays more.`;
  }
}
