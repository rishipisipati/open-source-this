import type { Schemas } from '../api/client';
import { healthWord, osLabel } from '../format';

export function tileLabel(d: Schemas['DeviceTile']): string {
  const state = d.status === 'offline' ? 'offline' : d.status === 'degraded' ? `degraded, ${healthWord[d.health]}` : healthWord[d.health];
  const parts = [d.hostname, `${osLabel[d.os]} ${d.role}`, state];
  if (d.status !== 'offline') parts.push(`CPU ${Math.round(d.cpu)} percent`);
  if (d.open_alert_count) parts.push(`${d.open_alert_count} open alert${d.open_alert_count === 1 ? '' : 's'}`);
  return parts.join(', ');
}
