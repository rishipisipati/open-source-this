/**
 * Deterministic 240-device fleet for UI tests and screenshot critique (Prism's examples hold one device).
 * Values are display fixtures only; the real API computes health/status/summary.
 */
import type { components } from '../../src/lib/api/schema';

type S = components['schemas'];

function rng(seed: number) {
  return () => {
    seed = (seed * 1664525 + 1013904223) % 4294967296;
    return seed / 4294967296;
  };
}
const uuid = (n: number, salt: number) => {
  const h = (n * 2654435761 + salt * 40503).toString(16).padStart(8, '0').slice(-8);
  return `${h}-0000-4000-8000-${(n + salt * 1000).toString(16).padStart(12, '0')}`;
};

const CLIENTS: [string, string, number, string][] = [
  ['Northwind Logistics', 'nw', 45, 'lower'],
  ['Alder Street Clinic', 'ASC', 38, 'upper'],
  ['Harbor Dental', 'HD', 41, 'upper'],
  ['Cedar & Pine Law', 'CPL', 36, 'upper'],
  ['Brightwater Schools', 'bws', 42, 'lower'],
  ['Kestrel Architects', 'KA', 38, 'upper']
];
const ROLES = ['FRONTDESK', 'OPS', 'ACCT', 'LAB', 'RECEPT', 'DESIGN', 'ADMIN', 'MGR'];
const SRV = ['db', 'file', 'dc', 'app', 'backup'];

export function buildFleet() {
  const r = rng(42);
  const clients: S['Client'][] = [];
  const devices: S['DeviceTile'][] = [];
  let n = 0;
  CLIENTS.forEach(([name, prefix, count, style], ci) => {
    const cid = uuid(ci + 1, 7);
    const list: S['DeviceTile'][] = [];
    for (let i = 0; i < count; i++) {
      n++;
      const server = i < 4;
      const role = server ? SRV[i % SRV.length] : ROLES[i % ROLES.length];
      const num = String((i % 12) + 1).padStart(2, '0');
      const host = style === 'lower' ? `${prefix}-${role.toLowerCase()}-${num}` : `${prefix}-${role}-${num}`;
      const offline = (name === 'Brightwater Schools' && i >= 28) || r() < 0.03;
      let cpu = 8 + r() * 50;
      let mem = 30 + r() * 35;
      let disk = 25 + r() * 60;
      const bump = r();
      if (bump > 0.985) cpu = 93 + r() * 6;
      else if (bump > 0.95) mem = 85 + r() * 7;
      else if (bump > 0.86) cpu = 75 + r() * 9;
      else if (bump > 0.7) cpu = 60 + r() * 14;
      if (r() > 0.99) disk = 3 + r() * 4;
      const worst = Math.max(cpu, mem, 100 - disk);
      let health = worst >= 93 ? 4 : worst >= 85 ? 3 : worst >= 75 ? 2 : worst >= 60 ? 1 : 0;
      const alerts = !offline && health >= 3 ? 1 : 0;
      if (alerts && health === 3 && r() > 0.5) health = 4;
      const status: S['DeviceStatus'] = offline ? 'offline' : alerts ? 'degraded' : 'online';
      list.push({
        id: uuid(n, 3),
        hostname: host.replace(/-(\d\d)$/, (_m, d) => `-${d}`) + (i >= 12 ? String.fromCharCode(97 + Math.floor(i / 12)) : ''),
        client_id: cid,
        os: server ? 'linux' : i % 7 === 0 ? 'macos' : 'windows',
        role: server ? 'server' : 'workstation',
        tags: server ? ['server'] : i % 5 === 0 ? ['front-desk'] : [],
        status,
        cpu: Math.round(cpu * 10) / 10,
        mem: Math.round(mem * 10) / 10,
        disk_free: Math.round(disk * 10) / 10,
        health,
        open_alert_count: alerts,
        worst_severity: alerts ? (health === 4 ? 'critical' : 'warning') : null,
        last_seen: offline ? '2026-11-15T09:40:00Z' : '2026-11-15T10:04:02Z'
      });
    }
    devices.push(...list);
    const tally = {
      online: list.filter((d) => d.status === 'online').length,
      degraded: list.filter((d) => d.status === 'degraded').length,
      offline: list.filter((d) => d.status === 'offline').length,
      critical_alerts: list.filter((d) => d.worst_severity === 'critical').length,
      open_alerts: list.reduce((a, d) => a + d.open_alert_count, 0)
    };
    clients.push({ id: cid, name, slug: name.toLowerCase().replace(/[^a-z]+/g, '-'), device_count: count, worst_health: Math.max(...list.map((d) => (d.status === 'offline' ? 0 : d.health))), tally });
  });
  const crit = devices.filter((d) => d.worst_severity === 'critical').length;
  const warn = devices.filter((d) => d.worst_severity === 'warning').length;
  const snapshot: S['FleetSnapshot'] = {
    seq: 100,
    generated_at: '2026-11-15T10:04:11Z',
    sample_interval_seconds: 30,
    summary: {
      total: devices.length,
      online: devices.filter((d) => d.status === 'online').length,
      degraded: devices.filter((d) => d.status === 'degraded').length,
      offline: devices.filter((d) => d.status === 'offline').length,
      open_alerts: { critical: crit, warning: warn, info: 0, total: crit + warn }
    },
    tags: ['front-desk', 'server'],
    devices
  };
  return { snapshot, clients: { items: clients } };
}
