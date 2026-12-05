import { test, expect, type Page } from '@playwright/test';

// Smoke test against a REAL running stack (API + DB + SPA served same-origin).
// Env: SMOKE_BASE_URL (web origin serving the SPA and /api), SMOKE_EMAIL, SMOKE_PASSWORD.
// Needs the demo seed (graphs, versions, at least one shared graph).
const EMAIL = process.env.SMOKE_EMAIL ?? 'admin@locus.dev';
const PASSWORD = process.env.SMOKE_PASSWORD ?? 'locus-demo-2026';

async function settled(page: Page) {
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0, { timeout: 15_000 });
  await expect(page.locator('[data-state="error"]:visible')).toHaveCount(0);
}

test('sign in, walk every screen, create + edit + reload a graph, sign out', async ({ page }) => {
  const pageErrors: string[] = [];
  page.on('pageerror', (e) => pageErrors.push(e.message));

  // ---------------------------------------------------------------- sign in
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await page.getByLabel('Email').fill(EMAIL);
  await page.getByLabel('Password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('button', { name: /Account/ })).toBeVisible();

  // ---------------------------------------------------------------- Library
  await expect(page.getByRole('heading', { level: 1, name: 'Your graphs' })).toBeVisible();
  await settled(page);
  const cards = page.getByTestId('graph-grid').getByRole('link');
  await expect(cards.first()).toBeVisible();
  await expect(page.getByTestId('examples').getByRole('link').first()).toBeVisible();
  // thumbnails are engine-rendered SVGs
  const thumb = await cards.first().locator('img').getAttribute('src');
  const svg = await page.request.get(thumb ?? '');
  expect(svg.headers()['content-type']).toContain('image/svg+xml');

  // ---------------------------------------------------------------- Workspace of a seeded graph
  const list = await (await page.request.get('/api/graphs?limit=200')).json();
  const seeded = list.items[0];
  const evaluated = page.waitForResponse((r) => r.url().endsWith('/api/evaluate') && r.status() === 200);
  await page.goto(`/g/${seeded.id}`);
  await expect(page.getByRole('heading', { level: 1, name: seeded.title })).toBeAttached();
  await evaluated;
  await settled(page);
  await expect(page.getByTestId('expr-row').first()).toBeVisible();
  await expect(page.getByText(/Evaluated in \d+ ms/)).toBeVisible();

  // ---------------------------------------------------------------- History
  await page.goto(`/g/${seeded.id}/history`);
  await expect(page.getByRole('heading', { level: 1, name: `History of ${seeded.title}` })).toBeAttached();
  await settled(page);

  // ---------------------------------------------------------------- Shared + Embed
  const shared = list.items.find((g: { share_slug: string | null }) => g.share_slug);
  expect(shared, 'seed has a shared graph').toBeTruthy();
  await page.goto(`/s/${shared.share_slug}`);
  await expect(page.getByRole('heading', { level: 1, name: shared.title })).toBeVisible();
  await expect(page.getByTestId('readonly-chip')).toBeVisible();
  await settled(page);
  await page.goto(`/embed/${shared.share_slug}`);
  await expect(page.getByRole('heading', { level: 1, name: shared.title })).toBeAttached();
  await expect(page.getByTestId('credit')).toBeVisible();
  await settled(page);

  // ---------------------------------------------------------------- C2: assessment profile on the seeded explore link
  const fi = list.items.find((g: { title: string; share_slug: string | null }) => g.title === 'Find the intersections' && g.share_slug);
  expect(fi, 'seed shares "Find the intersections"').toBeTruthy();
  const isPublicEval = (r: { url(): string; request(): { method(): string } }) =>
    r.url().endsWith(`/api/public/graphs/${fi.share_slug}/evaluate`) && r.request().method() === 'POST';
  const firstEval = page.waitForResponse((r) => isPublicEval(r) && r.status() === 200);
  await page.goto(`/s/${fi.share_slug}`);
  await expect(page.getByTestId('profile-chip')).toHaveText('Assessment profile: Explore · Regressions off · Points of interest off');
  // points of interest are blocked by the engine: no POI in any row, no POI dots on the canvas
  const ev1 = await (await firstEval).json();
  expect(ev1.results.length).toBeGreaterThan(0);
  for (const r of ev1.results) expect(r.pois).toEqual([]);
  await settled(page);
  await expect(page.locator('button[data-poi]')).toHaveCount(0);
  // explore: the viewer adds a row of their own; it is evaluated under the same profile (a parabola has
  // a root and a vertex, yet no POIs come back) and nothing is written
  const writes: string[] = [];
  const onReq = (r: { method(): string; url(): string }) => {
    if (r.method() !== 'GET' && !r.url().includes('/evaluate')) writes.push(`${r.method()} ${r.url()}`);
  };
  page.on('request', onReq);
  await page.getByRole('button', { name: 'Add expression' }).click();
  const mineEval = page.waitForResponse((r) => isPublicEval(r) && r.status() === 200 && (r.request().postData() ?? '').includes('y = x^2 - 4'));
  await page.getByRole('textbox').last().fill('y = x^2 - 4');
  const ev2 = await (await mineEval).json();
  const mine = ev2.results.at(-1);
  expect(mine.kind).toBe('explicit');
  expect(mine.polylines.length).toBeGreaterThan(0);
  expect(mine.pois).toEqual([]);
  page.off('request', onReq);
  expect(writes).toEqual([]);

  // ---------------------------------------------------------------- WRITE: create, type, autosave, reload
  await page.goto('/');
  await settled(page);
  const created = page.waitForResponse((r) => r.url().endsWith('/api/graphs') && r.request().method() === 'POST');
  await page.getByRole('button', { name: /New graph/ }).first().click();
  expect((await created).status()).toBe(201);
  await expect(page).toHaveURL(/\/g\/\d+$/);
  const row = page.getByLabel('Expression 1');
  await expect(row).toBeFocused();
  const saved = page.waitForResponse((r) => /\/api\/graphs\/\d+$/.test(r.url()) && r.request().method() === 'PATCH');
  const plotted = page.waitForResponse(
    (r) => r.url().endsWith('/api/evaluate') && r.status() === 200 && (r.request().postData() ?? '').includes('y = x^2 - 3'),
  );
  await row.fill('y = x^2 - 3');
  expect((await saved).status()).toBe(200);
  const res = await (await plotted).json();
  expect(res.results[0].kind).toBe('explicit');
  expect(res.results[0].polylines.length).toBeGreaterThan(0);
  await expect(page.getByTestId('save-state')).toHaveText('Saved just now');
  await expect(page.locator('button[data-kind="root"]').first()).toBeAttached();
  await page.reload();
  await expect(page.getByLabel('Expression 1')).toHaveValue('y = x^2 - 3');
  await settled(page);

  // ---------------------------------------------------------------- sign out
  await page.getByRole('button', { name: /Account/ }).click();
  const logout = page.waitForResponse((r) => r.url().endsWith('/api/auth/logout'));
  await page.getByRole('menuitem', { name: 'Sign out' }).click();
  expect((await logout).status()).toBe(204);
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await page.goto('/');
  await expect(page).toHaveURL(/\/sign-in/);

  expect(pageErrors).toEqual([]);
});
