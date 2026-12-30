// Header policy: HTML, JS, worker script, CSS and font responses carry the spec's headers
// exactly (CSP, no-store on HTML, no-referrer, nosniff) and the extras by presence.
import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';

const policy = JSON.parse(readFileSync(new URL('../../crates/host/security-headers.json', import.meta.url), 'utf8')) as {
  all: Record<string, string>;
  html: Record<string, string>;
  assets: Record<string, string>;
};
// The spec's policy, written out here so the test also catches a drift in the JSON.
const SPEC_CSP =
  "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; style-src 'self'; font-src 'self'; img-src 'self' data: blob:; connect-src 'none'; form-action 'none'; base-uri 'none'; frame-ancestors 'none'";
const EXACT = {
  'content-security-policy': SPEC_CSP,
  'referrer-policy': 'no-referrer',
  'x-content-type-options': 'nosniff',
};
const EXTRAS = ['cross-origin-opener-policy', 'cross-origin-resource-policy', 'permissions-policy'];

test('security headers on every kind of response', async ({ page, request }) => {
  expect(policy.all['Content-Security-Policy']).toBe(SPEC_CSP);
  const seen = new Map<string, Record<string, string>>();
  page.on('response', async (r) => seen.set(new URL(r.url()).pathname, await r.allHeaders()));
  await page.goto('/');
  await page.getByRole('button', { name: 'Try it with sample data' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Your tells' })).toBeVisible({ timeout: 60_000 });

  const html = await request.get('/');
  const paths = [...seen.keys()];
  const js = paths.find((p) => /^\/assets\/index-.*\.js$/.test(p));
  const worker = paths.find((p) => /^\/assets\/worker-.*\.js$/.test(p));
  const css = paths.find((p) => /\.css$/.test(p));
  const font = paths.find((p) => /\.woff2$/.test(p));
  expect([js, worker, css, font].every(Boolean), `found ${paths.join(', ')}`).toBe(true);

  const check = (h: Record<string, string>, kind: 'html' | 'asset') => {
    for (const [k, v] of Object.entries(EXACT)) expect(h[k], k).toBe(v);
    for (const k of EXTRAS) expect(h[k], k).toBeTruthy();
    for (const [k, v] of Object.entries(policy.all)) expect(h[k.toLowerCase()], k).toBe(v);
    if (kind === 'html') expect(h['cache-control']).toBe('no-store');
    else expect(h['cache-control']).toBe(policy.assets['Cache-Control']);
  };
  check(html.headers(), 'html');
  for (const p of [js!, worker!, css!, font!]) {
    const r = await request.get(p);
    expect(r.status()).toBe(200);
    check(r.headers(), 'asset');
  }
  // 404 and refused methods carry the policy too, and nothing accepts data.
  check((await request.get('/nope')).headers(), 'html');
  const post = await request.post('/', { data: 'x' });
  expect(post.status()).toBe(405);
  check(post.headers(), 'html');
});
