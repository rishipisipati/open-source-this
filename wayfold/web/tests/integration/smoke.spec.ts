import { test, expect, type Page } from '@playwright/test';

// Smoke test against a REAL running stack (API + DB + SPA served same-origin).
// Env: SMOKE_BASE_URL (web origin serving the SPA and /api), SMOKE_EMAIL, SMOKE_PASSWORD.
const EMAIL = process.env.SMOKE_EMAIL ?? 'admin@wayfold.dev';
const PASSWORD = process.env.SMOKE_PASSWORD ?? 'wayfold-demo-2026';

// FRONTEND/REVIEW: one entry per screen: [nav link label or null to goto path, path, h1].
// Trip-scoped screens (Planner, Discover, Party) are reached through the nav after opening the first trip card.
const ROUTES: [string | null, string, string | RegExp][] = [
  [null, '/', 'Trips'],
  ['Places', '/places', 'Places'],
  ['Trips', '/', 'Trips'],
  ['OPEN_FIRST_TRIP', '/trips/:id', /.+/],
  ['Discover', '/trips/:id/discover', 'Discover'],
  ['Party', '/trips/:id/party', 'Party'],
  ['Planner', '/trips/:id', /.+/],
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
    if (nav === 'OPEN_FIRST_TRIP') await page.getByRole('list', { name: 'Your trips' }).getByRole('link').first().click();
    else if (nav) await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: nav, exact: true }).click();
    else await page.goto(path);
    await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
    await settled(page);
  }

  // ---------------------------------------------------------------- WRITE ACTION
  // Rename the open trip on Party (PATCH /api/trips/{id}), check the Planner shows it, then rename it back.
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Party', exact: true }).click();
  await settled(page);
  const title = page.getByRole('complementary', { name: 'Trip settings' }).getByLabel('Title');
  const original = await title.inputValue();
  for (const next of [`${original} (smoke)`, original]) {
    await title.fill(next);
    const save = page.waitForResponse((r) => /\/api\/trips\/\d+$/.test(r.url()) && r.request().method() === 'PATCH');
    await page.getByRole('button', { name: 'Save settings' }).click();
    const res = await save;
    expect(res.ok()).toBe(true);
    expect(((await res.json()) as { title: string }).title).toBe(next);
    await expect(page.getByTestId('toast').first()).toContainText('Settings saved');
  }
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Planner', exact: true }).click();
  await expect(page.getByRole('heading', { level: 1, name: original })).toBeVisible();
  // ----------------------------------------------------------------------------------------

  await page.getByRole('button', { name: /Demo Admin|Account/ }).click();
  const logout = page.waitForResponse((r) => r.url().endsWith('/api/auth/logout'));
  await page.getByRole('menuitem', { name: 'Sign out' }).click();
  expect((await logout).status()).toBe(204);
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await page.goto('/');
  await expect(page).toHaveURL(/\/sign-in/);

  expect(pageErrors).toEqual([]);
});
