/** Signed-in user and the current company (shell state). */
import { api, unwrap, noteLedgerVersion, type Schemas } from '../api/client';
import { setCurrency } from '../format';
import { invalidate, prime } from './resource.svelte';

export type User = Schemas['User'];
export type Company = Schemas['Company'];
export type CapTable = Schemas['CapTable'];

const LAST_COMPANY = 'tranche.lastCompany';

class Session {
  user = $state<User | null>(null);
  checked = $state(false);
  companies = $state<Company[] | null>(null);
  companiesError = $state(false);
  company = $state<Company | null>(null);
  /** Stable palette index per series key (stakeholder id or group key) for the current company. */
  palette = $state<Record<string, number>>({});

  async check(): Promise<User | null> {
    try {
      this.user = await unwrap(api.GET('/auth/me'));
    } catch {
      this.user = null;
    }
    this.checked = true;
    return this.user;
  }

  async loadCompanies(force = false): Promise<Company[]> {
    if (this.companies && !force) return this.companies;
    try {
      const page = await unwrap(api.GET('/companies'));
      this.companies = page.items;
      this.companiesError = false;
      for (const c of page.items) noteLedgerVersion(c.id, c.ledgerVersion);
      return page.items;
    } catch (e) {
      this.companiesError = true;
      throw e;
    }
  }

  setCompany(c: Company | null): void {
    this.company = c;
    if (c) {
      setCurrency(c.currency);
      noteLedgerVersion(c.id, c.ledgerVersion);
      try {
        localStorage.setItem(LAST_COMPANY, c.id);
      } catch {
        /* ignore */
      }
    }
  }

  async ensureCompany(cid: string): Promise<Company | null> {
    if (this.company?.id === cid) return this.company;
    const fromList = this.companies?.find((c) => c.id === cid);
    if (fromList) {
      this.setCompany(fromList);
      this.palette = {};
      void this.refreshCompany(cid);
      return fromList;
    }
    try {
      const c = await unwrap(api.GET('/companies/{companyId}', { params: { path: { companyId: cid } } }));
      this.palette = {};
      this.setCompany(c);
      return c;
    } catch {
      return null;
    }
  }

  async refreshCompany(cid: string): Promise<void> {
    try {
      const c = await unwrap(api.GET('/companies/{companyId}', { params: { path: { companyId: cid } } }));
      if (this.company?.id === cid) this.setCompany(c);
    } catch {
      /* keep what we have */
    }
  }

  lastCompanyId(): string | null {
    try {
      return localStorage.getItem(LAST_COMPANY);
    } catch {
      return null;
    }
  }

  /** Assign palette indices in cap-table order (FD desc); employees & advisors share one series. */
  notePalette(cap: CapTable): void {
    if (Object.keys(this.palette).length > 0) return;
    const out: Record<string, number> = {};
    let i = 0;
    for (const row of cap.stakeholders) {
      const k = seriesKey(row.group, row.stakeholderId);
      if (!(k in out)) out[k] = i++;
    }
    this.palette = out;
  }

  /** After any ledger write. */
  afterLedgerWrite(cid: string): void {
    invalidate(`captable:${cid}`, `tx:${cid}`, `grants:${cid}`, `safes:${cid}`, `classes:${cid}`, `stakeholder:${cid}`, `overview:${cid}`, `waterfall:${cid}`);
    void this.refreshCompany(cid);
  }

  signOut(): void {
    this.user = null;
    this.company = null;
    this.companies = null;
    prime('noop', null);
  }
}

export function seriesKey(group: string, stakeholderId: string): string {
  return group === 'employees_advisors' ? 'group:employees_advisors' : stakeholderId;
}

export const session = new Session();
