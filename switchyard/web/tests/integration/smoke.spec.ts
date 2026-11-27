import { test, expect, type Page } from '@playwright/test';

// Smoke test against a REAL running stack (API + DB + SPA served same-origin).
// Env: SMOKE_BASE_URL (web origin serving the SPA and /api), SMOKE_EMAIL, SMOKE_PASSWORD.
const EMAIL = process.env.SMOKE_EMAIL ?? 'admin@switchyard.dev';
const PASSWORD = process.env.SMOKE_PASSWORD ?? 'switchyard-demo-2026';

// FRONTEND/REVIEW: one entry per screen: [nav link label or null to goto path, path, h1].
const ROUTES: [string | null, string, string][] = [
  ['Journeys', '/journeys', 'Journeys'],
  ['Segments', '/segments', 'Segments'],
  ['Messages', '/messages', 'Messages'],
  ['Profiles', '/profiles', 'Profiles'],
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

  // Profile detail: first row of the profiles table.
  await page.locator('tbody tr[data-row]').first().click();
  await expect(page).toHaveURL(/\/profiles\/\d+$/);
  await settled(page);

  // Journey canvas: open the first journey; the real engine answers the dry-run.
  await page.getByRole('link', { name: 'Journeys', exact: true }).click();
  await settled(page);
  await page.locator('tbody tr[data-row]').first().click();
  await expect(page).toHaveURL(/\/journeys\/\d+$/);
  await expect(page.locator('[data-node]').first()).toBeVisible();
  await expect(page.getByRole('status').filter({ hasText: 'Updated' })).toBeVisible({ timeout: 15_000 });
  await settled(page);

  // ---------------------------------------------------------------- WRITE ACTION
  // Save a journey draft through the canvas (PUT /api/journeys/{id} with revision), then undo,
  // which saves the original graph back.
  const put = () => page.waitForResponse((r) => /\/api\/journeys\/\d+$/.test(r.url()) && r.request().method() === 'PUT', { timeout: 15_000 });
  let saved = put();
  await page.getByRole('button', { name: /^Delay/ }).click();
  expect((await saved).status()).toBe(200);
  await expect(page.getByText('Draft saved')).toBeVisible();
  saved = put();
  await page.getByRole('button', { name: 'Undo' }).click();
  expect((await saved).status()).toBe(200);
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
