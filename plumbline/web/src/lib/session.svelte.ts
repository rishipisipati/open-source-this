import { api, unwrap, type Blueprint, type Domain, type Schemas } from './api/client';

class Session {
  me = $state<Schemas['Me'] | null>(null);
  blueprint = $state<Blueprint | null>(null);
  private bpPromise: Promise<Blueprint> | null = null;

  loadBlueprint(force = false): Promise<Blueprint> {
    if (!this.bpPromise || force) {
      this.bpPromise = unwrap(api.GET('/api/blueprint')).then((b) => (this.blueprint = b));
      this.bpPromise.catch(() => (this.bpPromise = null));
    }
    return this.bpPromise;
  }
  domain(id: number): Domain | undefined {
    return this.blueprint?.domains.find((d) => d.id === id);
  }
}
export const session = new Session();

const dotClasses = ['bg-chart-1', 'bg-chart-2', 'bg-chart-3', 'bg-chart-4', 'bg-chart-5'];
/** Chart colour class for a domain (by its blueprint position). */
export function domainDot(position: number | undefined): string {
  if (!position) return 'bg-fg-subtle';
  return dotClasses[(position - 1) % dotClasses.length];
}
export function domainName(id: number): string {
  return session.domain(id)?.name ?? `Domain ${id}`;
}
