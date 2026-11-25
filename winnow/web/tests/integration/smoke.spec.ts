import { test, expect, type Page } from '@playwright/test';

// Smoke test against a REAL running stack (API + DB + SPA served same-origin).
// Env: SMOKE_BASE_URL (web origin serving the SPA and /api), SMOKE_EMAIL, SMOKE_PASSWORD.
const EMAIL = process.env.SMOKE_EMAIL ?? 'admin@winnow.dev';
const PASSWORD = process.env.SMOKE_PASSWORD ?? 'winnow-demo-2026';

// FRONTEND/REVIEW: one entry per screen: [nav link label or null to goto path, path, h1].
const ROUTES: [string | null, string, string][] = [
  ['Search', '/search', 'Search'],
  ['Review', '/review', 'Review'],
  ['Privilege', '/privilege', 'Privilege'],
  ['Produce', '/productions', 'Productions'],
  ['Matter', '/matter', 'Matter'],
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

  // ---------------------------------------------------------------- WRITE ACTION
  // Code one document in Review with the keyboard and assert the API accepted it.
  await page.getByRole('link', { name: 'Review', exact: true }).click();
  await expect(page.getByRole('button', { name: /^Save & next/ })).toBeEnabled({ timeout: 15_000 });
  await page.locator('body').click({ position: { x: 700, y: 400 } });
  await page.keyboard.press('h');
  const save = page.waitForResponse((r) => /\/api\/documents\/\d+\/codes$/.test(r.url()) && r.request().method() === 'PUT');
  await page.keyboard.press('Enter');
  expect((await save).ok()).toBe(true);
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
