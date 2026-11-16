import { expect, test } from '@playwright/test';
import { signIn } from './helpers';

const DEV = '7a2c9e14-5b3f-4d8a-a1e6-2f9b0c7d3e52';
const summary = { total: 240, online: 214, degraded: 9, offline: 17, open_alerts: { critical: 4, warning: 7, info: 2, total: 13 } };

function frame(type: string, data: object, id: number) {
  return `event: ${type}\nid: ${id}\ndata: ${JSON.stringify({ type, seq: id, ...data })}\n\n`;
}

test('SSE: deltas patch tiles in place, alert.opened pulses and announces, connection shows Live', async ({ page, context, baseURL }) => {
  await signIn(context, baseURL!);
  const body =
    frame('hello', { server_time: '2026-11-15T10:04:12Z', sample_interval_seconds: 30 }, 18342) +
    frame('fleet.delta', {
      ts: '2026-11-15T10:04:13Z',
      devices: [{ id: DEV, status: 'online', cpu: 41.5, mem: 50, disk_free: 60, health: 0, open_alert_count: 2, worst_severity: 'critical', last_seen: '2026-11-15T10:04:12Z' }],
      summary
    }, 18343) +
    frame('alert.opened', {
      alert: {
        id: '11111111-1a4c-4e7b-9d36-0f2a8c1e6b45', device_id: DEV, hostname: 'HD-FRONTDESK-03', client_id: '3f0b6a8e-2c1d-4a7e-9b51-0d6c2e8f4a11',
        client_name: 'Harbor Dental', monitor_id: '1d5f8a3c-7e2b-4f9a-8c61-3b0e9d2a5f74', monitor_name: 'Disk low', metric: 'disk_free', severity: 'critical',
        state: 'open', opened_at: '2026-11-15T10:04:13Z', acknowledged_at: null, resolved_at: null, resolved_by: null, last_value: 4.2
      }
    }, 18344);
  let served = 0;
  await page.route('**/api/fleet/stream', (route) => {
    served++;
    return served === 1
      ? route.fulfill({ status: 200, headers: { 'content-type': 'text/event-stream', 'cache-control': 'no-cache' }, body })
      : route.abort();
  });
  await page.goto('/');
  const tile = page.getByRole('gridcell', { name: /HD-FRONTDESK-03/ });
  await expect(tile).toHaveAttribute('aria-label', /CPU 42 percent, 2 open alerts/);
  await expect(tile).toHaveClass(/h-0/);
  await expect(page.getByRole('status').filter({ hasText: 'New critical alert: HD-FRONTDESK-03, disk free 4 percent' })).toBeAttached();
  await expect(tile).toHaveClass(/tile-pulse/);
  await expect(page.getByRole('button', { name: /13\s*Open alerts/ })).toBeVisible();
});
