import { test, expect } from './fixtures';

test('g-key navigation, shortcut sheet, theme toggle, skip link', async ({ authed: page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Overview', level: 1 })).toBeVisible();
  await page.keyboard.press('g');
  await page.keyboard.press('t');
  await expect(page).toHaveURL(/\/tests$/);
  await expect(page.getByRole('link', { name: /Tests/ }).first()).toHaveAttribute('aria-current', 'page');
  await page.keyboard.press('g');
  await page.keyboard.press('q');
  await expect(page).toHaveURL(/\/quarantine$/);
  await page.keyboard.press('?');
  await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  const before = await page.evaluate(() => document.documentElement.className);
  await page.keyboard.press('t');
  const after = await page.evaluate(() => document.documentElement.className);
  expect(after).not.toBe(before);
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Quarantine', level: 1 })).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.className)).toBe(after);
  await page.keyboard.press('Tab');
  await expect(page.getByRole('link', { name: 'Skip to content' })).toBeFocused();
});

test('session expiry mid-use redirects to sign-in with banner', async ({ authed: page }) => {
  await page.goto('/runs');
  await expect(page.getByRole('heading', { name: 'Runs', level: 1 })).toBeVisible();
  await page.route('**/api/v1/projects/*/tests?*', (r) =>
    r.fulfill({
      status: 401,
      contentType: 'application/problem+json',
      body: JSON.stringify({ type: 'about:blank', title: 'Unauthorized', status: 401, request_id: 'x' }),
    }),
  );
  await page.keyboard.press('g');
  await page.keyboard.press('t');
  await expect(page).toHaveURL(/\/sign-in$/);
  await expect(page.getByText('Your session expired. Sign in again.')).toBeVisible();
});

test('unknown route renders a real not-found page', async ({ authed: page }) => {
  await page.goto('/nope');
  await expect(page.getByText('No such page.')).toBeVisible();
});
