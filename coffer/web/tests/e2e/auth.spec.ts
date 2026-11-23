import { test, expect } from '@playwright/test';

test('signs in with email and password and lands on Files', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await expect(page.getByText('Demo: admin@fernhill.example')).toBeVisible();
  await expect(page.getByText('Self-hosted. Your files stay in your own storage.')).toBeVisible();
  await expect(page.getByLabel('Email')).toBeFocused();
  await page.getByLabel('Email').fill('admin@fernhill.example');
  await page.getByLabel('Password').fill('fernhill-demo-2026');
  await page.getByLabel('Password').press('Enter');
  await expect(page.getByRole('heading', { level: 1, name: 'Files' })).toBeVisible();
  await expect(page).toHaveURL(/#\/files/);
  await expect(page.getByRole('status').filter({ hasText: 'Viewing as you (Admin)' })).toBeVisible();
});

test('shows the exact error copy for wrong credentials', async ({ page }) => {
  await page.route('**/api/auth/login', (r) =>
    r.fulfill({
      status: 401,
      contentType: 'application/problem+json',
      body: JSON.stringify({ type: 'about:blank', title: 'Email or password is incorrect', status: 401, code: 'invalid_credentials' }),
    }),
  );
  await page.goto('/');
  await page.getByLabel('Email').fill('admin@fernhill.example');
  await page.getByLabel('Password').fill('wrong');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText('Email or password is incorrect. Check both and try again.');
});

test('signs out from the user menu', async ({ page }) => {
  await page.goto('/');
  await page.getByLabel('Email').fill('admin@fernhill.example');
  await page.getByLabel('Password').fill('fernhill-demo-2026');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await page.getByRole('button', { name: /Account/ }).click();
  await page.getByRole('menuitem', { name: 'Sign out' }).click();
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
});
