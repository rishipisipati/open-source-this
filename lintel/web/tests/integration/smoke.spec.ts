/**
 * Integration smoke against a REAL Lintel API (not part of `npm run test:e2e`).
 *   SMOKE_BASE_URL=http://localhost:4173 LINTEL_DEMO_PASSWORD=... npm run test:smoke
 * SMOKE_BASE_URL is the vite preview (or api-served SPA) URL that proxies /api and /oidc.
 */
import { test, expect } from '@playwright/test';

const password = process.env.LINTEL_DEMO_PASSWORD;

test('admin signs in, walks every screen, toggles a draft rule and sees impact update', async ({ page }) => {
  test.skip(!password, 'LINTEL_DEMO_PASSWORD is not set');
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));

  await page.goto('/signin');
  await page.getByLabel('Email').fill('admin@lintel.dev');
  await page.getByLabel('Password').fill(password!);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Overview' })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Sign-ins, last 24 hours' })).toBeVisible();
  await expect(page.locator('a[href="/people"] >> text=/\\d+/').first()).toBeVisible();

  // People + drawer
  await page.goto('/people');
  const firstPerson = page.getByRole('table', { name: 'People' }).locator('tbody tr').first();
  await expect(firstPerson).toBeVisible();
  await firstPerson.getByRole('button').first().click();
  const drawer = page.getByRole('dialog');
  await expect(drawer.getByRole('tab', { name: 'Profile' })).toBeVisible();
  await drawer.getByRole('tab', { name: 'Apps' }).click();
  await expect(drawer.getByText('Apps this person can reach')).toBeVisible();
  await page.keyboard.press('Escape');

  // Groups
  await page.goto('/groups');
  await expect(page).toHaveURL(/\/groups\/.+/);
  await expect(page.getByRole('table', { name: /Members of/ }).locator('tbody tr').first()).toBeVisible();

  // Apps
  await page.goto('/apps');
  await expect(page.getByRole('list', { name: 'Registered apps' }).getByRole('listitem').first()).toBeVisible();

  // Policies -> Studio
  await page.goto('/policies');
  await page.getByRole('table', { name: 'Policies' }).locator('tbody tr').first().getByRole('link').click();
  await expect(page).toHaveURL(/\/policies\/.+/);
  const grid = page.getByRole('grid');
  await expect(grid).toBeVisible({ timeout: 15_000 });
  // The default pick may be an unassigned app (pre-check deny, empty rule steps), so assert the result + trace toggle.
  const result = page.getByRole('region', { name: 'Simulation result' });
  await expect(result).toBeVisible();
  await expect(result.getByRole('button', { name: 'Decision trace' })).toBeVisible();

  // Write action: toggle the first rule in the draft, see impact re-evaluated and the draft autosaved, then toggle back.
  const rules = page.getByRole('list', { name: 'Rules, in priority order' });
  const sw = rules.getByRole('switch').first();
  const before = await sw.getAttribute('aria-checked');
  const impact = page.waitForResponse((r) => r.url().endsWith('/impact') && r.request().method() === 'POST');
  const save = page.waitForResponse((r) => r.url().endsWith('/draft') && r.request().method() === 'PUT');
  await sw.click();
  expect((await impact).status()).toBe(200);
  expect((await save).status()).toBe(200);
  await expect(page.getByLabel('Impact counters')).not.toBeEmpty();
  await expect(page.getByText('Saved just now', { exact: true })).toBeVisible();

  const restore = page.waitForResponse((r) => r.url().endsWith('/draft') && r.request().method() === 'PUT');
  await sw.click();
  await restore;
  await expect(sw).toHaveAttribute('aria-checked', before ?? 'true');

  expect(errors).toEqual([]);
});
