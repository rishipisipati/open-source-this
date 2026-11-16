import { api, unwrap, type S } from '../api/client';

/** Bounded, unpaginated lists shared across screens (groups, apps, zones, policies). */
class Refs {
  groups = $state<S['GroupSummary'][]>([]);
  apps = $state<S['App'][]>([]);
  zones = $state<S['Zone'][]>([]);
  policies = $state<S['PolicySummary'][]>([]);
  private inflight: Partial<Record<string, Promise<void>>> = {};

  private once(key: string, fn: () => Promise<void>, force: boolean) {
    if (!force && this.inflight[key]) return this.inflight[key]!;
    const p = fn().catch((e) => {
      delete this.inflight[key];
      throw e;
    });
    this.inflight[key] = p;
    return p;
  }
  loadGroups(force = false) {
    return this.once('g', async () => { this.groups = (await unwrap(api.GET('/api/v1/groups'))).items; }, force);
  }
  loadApps(force = false) {
    return this.once('a', async () => { this.apps = (await unwrap(api.GET('/api/v1/apps'))).items; }, force);
  }
  loadZones(force = false) {
    return this.once('z', async () => { this.zones = (await unwrap(api.GET('/api/v1/network-zones'))).items; }, force);
  }
  loadPolicies(force = false) {
    return this.once('p', async () => { this.policies = (await unwrap(api.GET('/api/v1/policies'))).items; }, force);
  }
  groupName(id: string) {
    return this.groups.find((g) => g.id === id)?.name ?? 'Unknown group';
  }
  appName(id: string) {
    return this.apps.find((a) => a.id === id)?.display_name ?? 'Unknown app';
  }
  zoneName(id: string) {
    return this.zones.find((z) => z.id === id)?.name ?? 'Unknown zone';
  }
  get defaultZone() {
    return this.zones.find((z) => z.is_default) ?? this.zones[0];
  }
}
export const refs = new Refs();
