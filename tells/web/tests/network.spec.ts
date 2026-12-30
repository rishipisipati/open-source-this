// Network: after page load, nothing goes over the network through import, exploration,
// Hide names, removing an export and wiping. The page is loaded through a counting proxy in
// front of the real host, so "a request" means one that actually reached a server.
import http from 'node:http';
import type { AddressInfo } from 'node:net';
import { expect, test } from '@playwright/test';
import { PORT } from '../playwright.config';
import { SCREEN_NAMES, closePrompts, nav } from './helpers';

function countingProxy(): Promise<{ url: string; log: string[]; close: () => void }> {
  const log: string[] = [];
  const server = http.createServer((req, res) => {
    log.push(`${req.method} ${req.url}`);
    const up = http.request(
      { host: '127.0.0.1', port: PORT, method: req.method, path: req.url, headers: { ...req.headers, host: `127.0.0.1:${PORT}` } },
      (r) => {
        res.writeHead(r.statusCode ?? 502, r.headers);
        r.pipe(res);
      },
    );
    req.pipe(up);
  });
  return new Promise((resolve) =>
    server.listen(0, '127.0.0.1', () =>
      resolve({ url: `http://127.0.0.1:${(server.address() as AddressInfo).port}`, log, close: () => server.close() }),
    ),
  );
}

test('zero network requests after page load', async ({ page }) => {
  const proxy = await countingProxy();
  try {
    await page.goto(`${proxy.url}/`, { waitUntil: 'networkidle' });
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    const atLoad = proxy.log.length;
    expect(atLoad).toBeGreaterThan(2);

    await page.getByRole('button', { name: 'Try it with sample data' }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'Your tells' })).toBeVisible({ timeout: 60_000 });
    await closePrompts(page);
    for (const s of SCREEN_NAMES) await nav(page, s);
    await page.getByRole('switch', { name: 'Hide names' }).click();
    await nav(page, 'People');
    await page.getByRole('switch', { name: 'Hide names' }).click();
    await nav(page, "What's in here");
    await page.getByRole('button', { name: /^Remove / }).first().click();
    await expect(page.getByText(/was removed\.$/)).toBeVisible({ timeout: 60_000 });
    await page.waitForTimeout(500);

    const during = proxy.log.slice(atLoad);
    console.log(`page load: ${atLoad} requests; import, all screens, Hide names, remove: ${during.length}`);
    expect(during, 'requests after page load').toEqual([]);

    // Wipe loads a clean start page: only the app's own files, with GET, no data in the URL.
    const atWipe = proxy.log.length;
    await page.getByRole('button', { name: 'Wipe everything' }).first().click();
    await expect(page.getByText('Everything was wiped. Your original files are untouched.')).toBeVisible();
    await page.waitForLoadState('networkidle');
    const wipeReqs = proxy.log.slice(atWipe);
    console.log(`wipe reload: ${wipeReqs.join(', ')}`);
    expect(wipeReqs).toContain('GET /?wiped');
    for (const r of wipeReqs) expect(r).toMatch(/^GET \/(\?wiped|assets\/[\w.-]+)?$/);
  } finally {
    proxy.close();
  }
});
