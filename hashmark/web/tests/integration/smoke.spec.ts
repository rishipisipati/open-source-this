import { test, expect, type Page } from '@playwright/test';

// Smoke test against a REAL running stack (API + DB + SPA served same-origin).
// Env: SMOKE_BASE_URL (web origin serving the SPA and /api), SMOKE_EMAIL, SMOKE_PASSWORD.
const EMAIL = process.env.SMOKE_EMAIL ?? 'admin@hashmark.dev';
const PASSWORD = process.env.SMOKE_PASSWORD ?? 'hashmark-demo-2026';

// FRONTEND/REVIEW: one entry per screen: [nav link label or null to goto path, path, h1].
const ROUTES: [string | null, string, string][] = [
  [null, '/', 'Sessions'],
  ['Playlists', '/playlists', 'Playlists'],
  ['Code windows', '/code-windows', 'Code windows'],
  ['Sessions', '/', 'Sessions'],
];

async function settled(page: Page) {
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0, { timeout: 15_000 });
  await expect(page.locator('[data-state="error"]:visible')).toHaveCount(0);
}

test('sign in, walk every screen, one write, sign out', async ({ page }) => {
  const pageErrors: string[] = [];
  page.on('pageerror', (e) => pageErrors.push(e.message));

  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await page.getByLabel('Email').fill(EMAIL);
  await page.getByLabel('Password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('button', { name: /Demo Admin|Account/ })).toBeVisible();

  for (const [nav, path, heading] of ROUTES) {
    if (nav) await page.getByRole('link', { name: nav, exact: true }).click();
    else await page.goto(path);
    await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
    await settled(page);
  }

  // Session-scoped screens: first simulated session -> Code -> Analyze; first playlist editor.
  await page.locator('tbody tr[data-row]').filter({ hasText: 'Simulator' }).first().click();
  await expect(page).toHaveURL(/\/sessions\/\d+\/code$/);
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  await settled(page);
  await expect(page.getByTestId('code-grid')).toBeVisible();

  // ---------------------------------------------------------------- WRITE ACTION
  // Press the first code button on a sim match: POST /instances must succeed and the server's instance
  // must appear on the timeline; then Ctrl+Z deletes it again (DELETE 204) so the demo data stays as seeded.
  const before = await page.locator('[data-bar]').count();
  const press = page.waitForResponse((r) => /\/api\/matches\/\d+\/instances$/.test(r.url()) && r.request().method() === 'POST');
  await page.getByTestId('code-grid').getByRole('button').first().click();
  const res = await press;
  expect(res.status()).toBe(200);
  const change = await res.json();
  expect(change.instances.length).toBeGreaterThan(0);
  await expect(page.locator(`[data-bar="${change.primary_id}"]`)).toBeAttached();
  expect(await page.locator('[data-bar]').count()).toBeGreaterThanOrEqual(before);
  if (change.action === 'created' || change.action === 'started') {
    const undo = page.waitForResponse((r) => /\/api\/instances\/\d+$/.test(r.url()) && r.request().method() === 'DELETE');
    await page.keyboard.press('Control+z');
    expect((await undo).status()).toBe(204);
  }
  // ----------------------------------------------------------------------------------------

  await page.getByRole('link', { name: 'Analyze' }).click();
  await expect(page).toHaveURL(/\/sessions\/\d+\/analyze$/);
  await settled(page);
  await expect(page.getByTestId('sorter-words')).not.toBeEmpty();

  await page.getByRole('link', { name: 'Playlists', exact: true }).click();
  await settled(page);
  const pl = page.locator('tbody tr[data-row]').first();
  if (await pl.count()) {
    await pl.click();
    await expect(page).toHaveURL(/\/playlists\/\d+$/);
    await settled(page);
    await expect(page.getByRole('list', { name: 'Clips' })).toBeVisible();
  }

  await page.getByRole('button', { name: /Demo Admin|Account/ }).click();
  const logout = page.waitForResponse((r) => r.url().endsWith('/api/auth/logout'));
  await page.getByRole('menuitem', { name: 'Sign out' }).click();
  expect((await logout).status()).toBe(204);
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await page.goto('/');
  await expect(page).toHaveURL(/\/sign-in/);

  expect(pageErrors).toEqual([]);
});
