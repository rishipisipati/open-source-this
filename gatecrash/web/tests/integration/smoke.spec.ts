import { test, expect, type Page } from '@playwright/test';

// Smoke test against a REAL running stack (API + DB + SPA served same-origin).
// Env: SMOKE_BASE_URL (web origin serving the SPA and /api), SMOKE_EMAIL, SMOKE_PASSWORD.
const EMAIL = process.env.SMOKE_EMAIL ?? 'admin@gatecrash.dev';
const PASSWORD = process.env.SMOKE_PASSWORD ?? 'gatecrash-demo-2026';

// FRONTEND/REVIEW: one entry per screen: [nav link label or null to goto path, path, h1].
const ROUTES: [string | null, string, string][] = [
  [null, '/', 'Garage'],
  ['Banks', '/banks', 'Banks'],
  ['Progress', '/progress', 'Progress'],
  ['Trophies', '/trophies', 'Trophy room'],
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

  // Bank detail (first bank in the list) and its items table
  await page.getByRole('link', { name: 'Banks', exact: true }).click();
  await page.locator('tbody tr[data-row]').first().click();
  await expect(page).toHaveURL(/\/banks\/\d+$/);
  await settled(page);
  await expect(page.getByRole('table', { name: /Questions in/ }).locator('tbody tr[data-row], tbody tr').first()).toBeVisible();

  // ---------------------------------------------------------------- WRITE ACTION
  // Start a real Speedrun from the Garage, answer one gate by committing, then end it and open results.
  await page.getByRole('link', { name: 'Garage', exact: true }).click();
  await settled(page);
  await page.getByRole('radio', { name: 'Speedrun' }).click();
  const started = page.waitForResponse((r) => new URL(r.url()).pathname === '/api/rides' && r.request().method() === 'POST');
  await page.getByRole('button', { name: /Start speedrun/ }).click();
  const st = await started;
  expect(st.status()).toBe(201);
  expect(((await st.json()) as { ride: { mode: string } }).ride.mode).toBe('speedrun');
  await expect(page.getByTestId('live-polite')).toContainText('Question 1:', { timeout: 15_000 }); // announced at "Go!"
  const answered = page.waitForResponse((r) => /\/api\/rides\/\d+\/answers$/.test(new URL(r.url()).pathname));
  await page.keyboard.press('Space');
  const ans = await answered;
  expect(ans.status()).toBe(200);
  const body = (await ans.json()) as { outcome: { correct: boolean }; ride: { gates: number } };
  expect(body.ride.gates).toBe(1);
  await expect(page.getByTestId('live-polite')).toContainText(/Correct|Not quite/, { timeout: 15_000 });
  await page.keyboard.press('Escape');
  await page.getByRole('dialog', { name: 'Paused' }).getByRole('button', { name: 'End run' }).click();
  const quit = page.waitForResponse((r) => /\/api\/rides\/\d+\/quit$/.test(new URL(r.url()).pathname));
  await page.getByRole('dialog', { name: 'End this run?' }).getByRole('button', { name: 'End run' }).click();
  expect((await quit).status()).toBe(200);
  await page.getByRole('button', { name: /See results/ }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Ride results' })).toBeVisible();
  await settled(page);
  await expect(page.getByRole('table', { name: 'Gate by gate' }).locator('tbody tr[data-row]')).toHaveCount(1);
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
