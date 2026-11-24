import { api, unwrap } from '../api/client';
import type { Product, Site, Terminal, Truck } from '../api/types';

/** Reference data cached for the session (products, sites, terminals, trucks). */
class Lookups {
  products = $state<Product[]>([]);
  sites = $state<Site[]>([]);
  terminals = $state<Terminal[]>([]);
  trucks = $state<Truck[]>([]);
  private pending: Partial<Record<'products' | 'sites' | 'terminals' | 'trucks', Promise<void>>> = {};

  loadProducts(force = false) {
    if (!force && this.pending.products) return this.pending.products;
    return (this.pending.products = unwrap(api.GET('/api/products')).then((r) => {
      this.products = r;
    }).catch((e) => { delete this.pending.products; throw e; }));
  }
  loadSites(force = false) {
    if (!force && this.pending.sites) return this.pending.sites;
    return (this.pending.sites = unwrap(api.GET('/api/sites')).then((r) => {
      this.sites = r;
    }).catch((e) => { delete this.pending.sites; throw e; }));
  }
  loadTerminals(force = false) {
    if (!force && this.pending.terminals) return this.pending.terminals;
    return (this.pending.terminals = unwrap(api.GET('/api/terminals')).then((r) => {
      this.terminals = r;
    }).catch((e) => { delete this.pending.terminals; throw e; }));
  }
  loadTrucks(force = false) {
    if (!force && this.pending.trucks) return this.pending.trucks;
    return (this.pending.trucks = unwrap(api.GET('/api/trucks')).then((r) => {
      this.trucks = r;
    }).catch((e) => { delete this.pending.trucks; throw e; }));
  }
  reset() {
    this.pending = {};
  }
  terminalName(id: number) {
    return this.terminals.find((t) => t.id === id)?.name ?? `Terminal ${id}`;
  }
  supplierName(id: number) {
    for (const t of this.terminals) for (const c of t.contracts) if (c.supplier.id === id) return c.supplier.name;
    return `Supplier ${id}`;
  }
  product(id: number) {
    return this.products.find((p) => p.id === id);
  }
}
export const lookups = new Lookups();
