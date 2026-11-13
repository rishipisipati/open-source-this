/** The 8 ledger transaction types (F6 + C-001 `authorize_pool`, accelerator 8). */
import type { Schemas } from './api/client';

export type TxType = Schemas['TransactionType'];

export interface TxTypeMeta {
  type: TxType;
  label: string;
  short: string;
  accel: number;
  keywords: string;
  submit: string;
}

export const TX_TYPES: TxTypeMeta[] = [
  { type: 'issue_shares', label: 'Issue shares', short: 'Issue', accel: 1, keywords: 'stock common', submit: 'Issue shares' },
  { type: 'grant_options', label: 'Grant options', short: 'Grant', accel: 2, keywords: 'iso nso equity', submit: 'Grant options' },
  { type: 'exercise', label: 'Exercise options', short: 'Exercise', accel: 3, keywords: 'exercise', submit: 'Record exercise' },
  { type: 'transfer', label: 'Transfer shares', short: 'Transfer', accel: 4, keywords: 'secondary', submit: 'Record transfer' },
  { type: 'cancel', label: 'Cancel / forfeit', short: 'Cancel', accel: 5, keywords: 'terminate repurchase', submit: 'Cancel' },
  { type: 'issue_safe', label: 'Issue SAFE', short: 'SAFE', accel: 6, keywords: 'convertible note', submit: 'Issue SAFE' },
  { type: 'convert', label: 'Convert SAFE', short: 'Convert', accel: 7, keywords: 'conversion', submit: 'Convert SAFE' },
  { type: 'authorize_pool', label: 'Increase option pool', short: 'Pool', accel: 8, keywords: 'authorize pool reserve top up', submit: 'Increase option pool' },
];

export function txMeta(t: string): TxTypeMeta {
  return TX_TYPES.find((x) => x.type === t) ?? (TX_TYPES[0] as TxTypeMeta);
}
