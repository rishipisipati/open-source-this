/**
 * Playwright route handler serving the rich Northwind fixture for dev screenshots.
 * Anything not handled here falls through to the Prism mock (the frozen contract).
 */
import type { Page, Route } from '@playwright/test';
import * as F from './northwind';

function json(route: Route, body: unknown, status = 200, headers: Record<string, string> = {}) {
  return route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(body), headers: { ETag: '"31"', ...headers } });
}

export async function installFixtureApi(page: Page, opts: { emptyCompany?: boolean } = {}): Promise<void> {
  await page.route('**/api/**', async (route) => {
    const req = route.request();
    const url = new URL(req.url());
    const p = url.pathname.replace(/^\/api/, '');
    const q = url.searchParams;
    const method = req.method();
    const c = `/companies/${F.CID}`;

    if (p === '/auth/me') return json(route, { id: '0192f0a0-0000-7000-8000-000000000001', username: 'admin', displayName: 'Maya Okafor', role: 'admin' });
    if (p === '/auth/status') return json(route, { setupRequired: false, instanceHost: 'cap.northwind.example', version: '1.0.0' });
    if (p === '/companies' && method === 'GET') return json(route, { items: [F.company2, F.company].sort((a, b) => a.name.localeCompare(b.name)), nextCursor: null, total: 2 });
    if (p === c && method === 'GET') return json(route, F.company);
    if (p === `/companies/${F.CID2}` && method === 'GET') return json(route, F.company2);
    if (opts.emptyCompany && p.startsWith(`/companies/${F.CID2}/`)) {
      if (p.endsWith('/cap-table')) {
        const e = F.project('2000-01-01');
        return json(route, { ...e, companyId: F.CID2, asOf: F.TODAY, timeline: { firstTxDate: null, events: [] }, lastPricedRound: null });
      }
      return json(route, { items: [], nextCursor: null, total: 0, ledgerVersion: 0 });
    }
    if (p === `${c}/cap-table`) return json(route, F.project(q.get('asOf') ?? F.TODAY), 200, { ETag: `W/"47:${q.get('asOf') ?? F.TODAY}"` });
    if (p === `${c}/transactions` && method === 'GET') {
      let items = [...F.transactions];
      const status = q.get('status') ?? 'active';
      if (status !== 'all') items = items.filter((t) => t.status === status);
      const types = q.get('type')?.split(',').filter(Boolean);
      if (types?.length) items = items.filter((t) => types.includes(t.type));
      const sh = q.get('stakeholderId');
      if (sh) items = items.filter((t) => JSON.stringify(t.input).includes(sh) || F.grantsAsOf(F.TODAY, { stakeholderId: sh }).some((g) => JSON.stringify(t.input).includes(g.id)));
      const from = q.get('from');
      const to = q.get('to');
      if (from) items = items.filter((t) => t.effectiveDate >= from);
      if (to) items = items.filter((t) => t.effectiveDate <= to);
      const qq = q.get('q')?.toLowerCase();
      if (qq) items = items.filter((t) => JSON.stringify(t.input).toLowerCase().includes(qq) || F.stakeholders.some((s) => s.name.toLowerCase().includes(qq) && JSON.stringify(t.input).includes(s.id)));
      items.sort((a, b) => b.effectiveDate.localeCompare(a.effectiveDate) || b.seq - a.seq);
      const limit = Number(q.get('limit') ?? 50);
      return json(route, { items: items.slice(0, limit), nextCursor: null, total: items.length, ledgerVersion: 31 });
    }
    const txm = new RegExp(`^${c}/transactions/([^/]+)$`).exec(p);
    if (txm && method === 'GET') {
      const t = F.transactions.find((x) => x.id === txm[1]);
      if (!t) return json(route, { type: 'about:blank', title: 'Not found', status: 404, code: 'not_found', requestId: 'r1' }, 404);
      const deps = t.input.type === 'grant_options' ? F.transactions.filter((x) => x.status === 'active' && JSON.stringify(x.input).includes(`"grantId":"${t.id}"`)).map((x) => ({ transactionId: x.id, seq: x.seq, type: x.type, effectiveDate: x.effectiveDate })) : [];
      return json(route, { ...t, history: [{ transactionId: t.id, seq: t.seq, status: t.status, createdAt: t.createdAt, createdBy: t.createdBy, changedFields: [] }], dependents: deps });
    }
    if (p === `${c}/transactions/validate` && method === 'POST') {
      return json(route, { valid: true, ledgerVersion: 31, errors: [], derived: { available: { kind: 'pool_available', quantity: 727000, asOf: F.TODAY } }, impact: null });
    }
    if (p === `${c}/grants`) return json(route, { items: F.grantsAsOf(q.get('asOf') ?? F.TODAY, { stakeholderId: q.get('stakeholderId'), status: q.get('status'), schedule: q.get('include') === 'schedule' }), nextCursor: null, total: 0 });
    if (p === `${c}/safes`) return json(route, { items: F.safesAsOf(q.get('asOf') ?? F.TODAY, q.get('status'), q.get('stakeholderId')), nextCursor: null, total: 0 });
    if (p === `${c}/stakeholders` && method === 'GET') return json(route, { items: F.stakeholders, nextCursor: null, total: F.stakeholders.length });
    const shm = new RegExp(`^${c}/stakeholders/([^/]+)$`).exec(p);
    if (shm && method === 'GET') {
      const d = F.stakeholderDetail(shm[1] as string);
      return d ? json(route, d) : json(route, { type: 'about:blank', title: 'Not found', status: 404, code: 'not_found', requestId: 'r1' }, 404);
    }
    if (p === `${c}/share-classes` && method === 'GET') return json(route, { items: F.shareClasses, nextCursor: null, total: 3 });
    if (p === `${c}/scenarios` && method === 'GET') return json(route, F.scenarioPage());
    const scm = new RegExp(`^${c}/scenarios/([^/]+)$`).exec(p);
    if (scm && method === 'GET') {
      const s = F.scenarios.find((x) => x.id === scm[1]);
      return s ? json(route, s, 200, { ETag: `"${s.revision}"` }) : json(route, { type: 'about:blank', title: 'Not found', status: 404, code: 'not_found', requestId: 'r1' }, 404);
    }
    if (p === `${c}/waterfall`) return json(route, F.waterfall(q.get('exitValue') ?? '45000000', q.get('expenses') ?? '0', (q.get('options') as 'all_outstanding') ?? 'all_outstanding', q.get('scenarioId')));
    if (p === `${c}/explain`) return json(route, { ...F.explainMaya, explainId: q.get('id') ?? F.explainMaya.explainId });
    return route.fallback();
  });
}
