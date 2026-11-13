/** Typed loaders for screens (all via the generated client). Keys feed the resource cache. */
import { api, unwrap, noteLedgerVersion, type Schemas } from './api/client';

export const keys = {
  cap: (cid: string, asOf: string) => `captable:${cid}:${asOf}`,
  classes: (cid: string) => `classes:${cid}`,
  stakeholders: (cid: string) => `stakeholders:${cid}`,
  safes: (cid: string, status: 'outstanding' | 'all' = 'all', sid = '') => `safes:${cid}:${status}:${sid}`,
  grants: (cid: string, sid = '', status: 'outstanding' | 'all' = 'all', schedule = false) => `grants:${cid}:${sid}:${status}:${schedule ? 's' : ''}`,
  scenarios: (cid: string) => `scenarios:${cid}`,
};

export async function getCap(cid: string, asOf?: string | null): Promise<Schemas['CapTable']> {
  const cap = await unwrap(api.GET('/companies/{companyId}/cap-table', { params: { path: { companyId: cid }, query: asOf ? { asOf } : {} } }));
  noteLedgerVersion(cid, cap.ledgerVersion);
  return cap;
}
export async function getClasses(cid: string): Promise<Schemas['ShareClass'][]> {
  return (await unwrap(api.GET('/companies/{companyId}/share-classes', { params: { path: { companyId: cid } } }))).items;
}
export async function getStakeholders(cid: string): Promise<Schemas['Stakeholder'][]> {
  return (await unwrap(api.GET('/companies/{companyId}/stakeholders', { params: { path: { companyId: cid }, query: { limit: 500 } } }))).items;
}
export async function getSafes(cid: string, status: 'outstanding' | 'all' = 'all', stakeholderId?: string): Promise<Schemas['Safe'][]> {
  return (
    await unwrap(
      api.GET('/companies/{companyId}/safes', {
        params: { path: { companyId: cid }, query: { status, ...(stakeholderId ? { stakeholderId } : {}) } },
      }),
    )
  ).items;
}
export async function getGrants(cid: string, opts: { stakeholderId?: string; status?: 'outstanding' | 'all'; schedule?: boolean; asOf?: string } = {}): Promise<Schemas['Grant'][]> {
  return (
    await unwrap(
      api.GET('/companies/{companyId}/grants', {
        params: {
          path: { companyId: cid },
          query: {
            ...(opts.stakeholderId ? { stakeholderId: opts.stakeholderId } : {}),
            status: opts.status ?? 'all',
            ...(opts.schedule ? { include: 'schedule' as const } : {}),
            ...(opts.asOf ? { asOf: opts.asOf } : {}),
          },
        },
      }),
    )
  ).items;
}
export async function getScenarios(cid: string): Promise<Schemas['ScenarioSummary'][]> {
  return (await unwrap(api.GET('/companies/{companyId}/scenarios', { params: { path: { companyId: cid } } }))).items;
}
