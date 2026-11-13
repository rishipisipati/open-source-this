import { test, expect } from '@playwright/test';
import { C } from './helpers';

test.describe('Sign in', () => {
  test('redirects to sign-in, validates inline, signs in and lands on the company', async ({ page }) => {
    // The real server sets the session cookie on login; Prism can't, so add it to the mocked response.
    await page.route('**/api/auth/login', async (route) => {
      const res = await route.fetch();
      await route.fulfill({ response: res, headers: { ...res.headers(), 'set-cookie': 'tranche_session=e2e-session; Path=/; HttpOnly; SameSite=Lax' } });
    });

    await page.goto(`${C}/captable`);
    await expect(page).toHaveURL(/\/login\?next=/);
    await expect(page.getByRole('heading', { level: 1, name: 'Sign in to Tranche' })).toBeVisible();

    // Submit empty: inline errors that say what to fix, focus moves to the first invalid field.
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page.getByText('Enter your username.')).toBeVisible();
    await expect(page.getByText('Enter your password.')).toBeVisible();
    await expect(page.getByLabel('Username')).toBeFocused();
    await expect(page.getByLabel('Username')).toHaveAttribute('aria-invalid', 'true');

    await page.getByLabel('Username').fill('admin');
    await page.getByLabel('Password', { exact: true }).fill('correct horse battery staple');
    await page.getByRole('button', { name: 'Sign in' }).click();

    // `next` is honoured.
    await expect(page).toHaveURL(new RegExp(`${C}/captable`));
    await expect(page.getByRole('heading', { level: 1, name: 'Cap table' })).toBeVisible();
  });
});
