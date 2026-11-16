import type { S } from '../../lib/api/client';
import { refs } from '../../lib/stores/refs.svelte';
import { platformLabel, cap } from '../../lib/util';

type Cond = S['Condition'];
export type Field = Cond['field'];

/** Grammar from ADR §4: allowed operators per field (display/editing only, never evaluated here). */
export const FIELD_OPS: Record<Field, Cond['op'][]> = {
  group: ['any_of'],
  app: ['any_of'],
  zone: ['in', 'not_in'],
  country: ['in', 'not_in'],
  platform: ['in'],
  risk: ['gte'],
};
export const FIELD_LABEL: Record<Field, string> = {
  group: 'Group',
  app: 'App',
  zone: 'Network zone',
  country: 'Country',
  platform: 'Device platform',
  risk: 'Risk',
};
export const FIELD_KEY: Record<Field, string> = { group: 'group', app: 'app', zone: 'zone', country: 'country', platform: 'device', risk: 'risk' };
export const OP_LABEL: Record<Cond['op'], string> = { any_of: 'is any of', in: 'is in', not_in: 'is not in', gte: 'is at least' };

export function valueName(field: Field, v: string): string {
  switch (field) {
    case 'group':
      return refs.groupName(v);
    case 'app':
      return refs.appName(v);
    case 'zone':
      return refs.zoneName(v);
    case 'platform':
      return platformLabel(v);
    case 'risk':
      return v;
    default:
      return v;
  }
}

export function condText(c: Cond): string {
  const names = c.values.map((v) => valueName(c.field, v));
  const k = FIELD_KEY[c.field];
  if (c.op === 'gte') return `${k} >= ${names[0] ?? '?'}`;
  if (names.length === 1) return `${k} ${c.op === 'not_in' ? '≠' : '='} ${names[0]}`;
  return `${k} ${c.op === 'not_in' ? '∉' : 'in'} [${names.join(', ')}]`;
}

export function condSpoken(c: Cond): string {
  const names = c.values.map((v) => valueName(c.field, v));
  return `${FIELD_LABEL[c.field]} ${OP_LABEL[c.op]} ${names.join(', ')}`;
}

export function defaultCondition(field: Field): Cond {
  const op = FIELD_OPS[field][0]!;
  return { field, op, values: field === 'risk' ? ['high'] : [] };
}

export function riskLabel(r: string) {
  return cap(r);
}
