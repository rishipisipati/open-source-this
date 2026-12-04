import { expect, test } from '@playwright/test';
import { asStaff, expectAccessible } from './helpers';

test('unauthenticated visit goes to sign-in, sign-in lands on Items', async ({ page }) => {
  await page.goto('/items');
  await expect(page).toHaveURL(/\/signin\?next=%2Fitems/);
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await expect(page.getByLabel('Email')).toBeFocused();
  await expectAccessible(page, 'sign-in');
  await page.getByLabel('Email').fill('admin@plumbline.dev');
  await page.getByLabel('Password').fill('correct horse');
  // Prism accepts any password; the browser now needs the cookie the real API would set.
  await page.context().addCookies([{ name: 'pl_session', value: 'e2e', url: page.url() }]);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page).toHaveURL(/\/items$/);
  await expect(page.getByRole('grid', { name: 'Item bank' })).toBeVisible();
});

test('sign-in shows the exact error copy on 401 and 429', async ({ page }) => {
  let status = 401;
  await page.route('**/api/auth/login', (r) =>
    r.fulfill({ status, contentType: 'application/problem+json', body: JSON.stringify({ type: '/problems/x', title: 'x', status, code: status === 401 ? 'bad-credentials' : 'too-many-requests' }) }),
  );
  await page.goto('/signin');
  await page.getByLabel('Email').fill('admin@plumbline.dev');
  await page.getByLabel('Password').fill('nope');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toHaveText('Email or password is incorrect. Check both and try again.');
  await expect(page.getByLabel('Password')).toBeFocused();
  status = 429;
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText('Too many attempts. Wait 60 seconds and try again.');
  await expect(page.getByRole('link', { name: 'Enter your access code' })).toHaveAttribute('href', '/take');
});

test('app shell: nav, g-shortcuts, shortcut sheet, theme toggle', async ({ page, context, baseURL }) => {
  await asStaff(context, baseURL!);
  await page.goto('/items');
  const nav = page.getByRole('navigation', { name: 'Main' });
  await expect(nav.getByRole('link', { name: 'Items' })).toHaveAttribute('aria-current', 'page');
  await expect(page.getByText('Certified Cloud Operations Associate').first()).toBeVisible();
  await page.keyboard.press('g');
  await page.keyboard.press('s');
  await expect(page).toHaveURL(/\/sittings/);
  await expect(nav.getByRole('link', { name: 'Sittings' })).toHaveAttribute('aria-current', 'page');
  await page.keyboard.press('g');
  await page.keyboard.press('r');
  await expect(page).toHaveURL(/\/results/);
  await page.keyboard.press('?');
  const sheet = page.getByRole('alertdialog', { name: 'Keyboard shortcuts' });
  await expect(sheet).toBeVisible();
  await expectAccessible(page, 'shortcut sheet');
  await page.keyboard.press('Escape');
  await expect(sheet).toBeHidden();

  const toggle = page.getByTestId('theme-toggle');
  await expect(toggle).toHaveAccessibleName(/Theme: System/);
  await toggle.click();
  await expect(page.locator('html')).toHaveClass(/light/);
  await toggle.click();
  await expect(page.locator('html')).toHaveClass(/dark/);
  expect(await page.evaluate(() => localStorage.getItem('pl-theme'))).toBe('dark');
  await page.reload();
  await expect(page.locator('html')).toHaveClass(/dark/);
  await expectAccessible(page, 'results (dark)');
  await toggle.click();
  await expect(page.locator('html')).not.toHaveClass(/dark|light/);

  await page.getByRole('button', { name: /Account/ }).click();
  await page.getByRole('menuitem', { name: 'Sign out' }).click();
  await expect(page).toHaveURL(/\/signin/);
});
