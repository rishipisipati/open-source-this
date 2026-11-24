import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, problem, withSession } from './helpers';

test('unauthenticated visit shows sign-in, then signs in to Inventory', async ({ page, context }) => {
  await page.goto('/dispatch');
  await expect(page).toHaveURL(/\/sign-in\?next=%2Fdispatch/);
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await expect(page.getByLabel('Email')).toBeFocused();
  await expectNoSeriousA11y(page, 'sign-in');

  await page.getByLabel('Email').fill('admin@ullage.test');
  await page.getByLabel('Password').fill('correct-horse-battery');
  // The real API sets an HttpOnly cookie on 200; Prism can't, so emulate it.
  await withSession(context);
  await page.getByLabel('Password').press('Enter');
  await expect(page).toHaveURL(/\/dispatch$/);
  await expect(page.getByRole('heading', { name: 'Dispatch Board' })).toBeVisible();
});

test('wrong password shows the spec error copy', async ({ page }) => {
  await page.route('**/api/auth/login', (r) => r.fulfill(problem(401, 'Email or password is incorrect.')));
  await page.goto('/sign-in');
  await page.getByLabel('Email').fill('admin@ullage.test');
  await page.getByLabel('Password').fill('nope');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText('Email or password is incorrect. Check them and try again.');
});

test('unreachable server shows network copy', async ({ page }) => {
  await page.route('**/api/auth/login', (r) => r.abort('failed'));
  await page.goto('/sign-in');
  await page.getByLabel('Email').fill('admin@ullage.test');
  await page.getByLabel('Password').fill('x');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText("Can't reach the Ullage server. Check your connection and retry.");
});

test('sign out returns to sign-in', async ({ page, context }) => {
  await withSession(context);
  await page.goto('/inventory');
  await page.getByRole('button', { name: /Demo Admin/ }).click();
  await page.getByRole('menuitem', { name: 'Sign out' }).click();
  await expect(page).toHaveURL(/\/sign-in/);
});

test('global g-shortcuts navigate and theme toggle works', async ({ page, context }) => {
  await withSession(context);
  await page.goto('/inventory');
  await expect(page.getByRole('heading', { name: 'Inventory' })).toBeVisible();
  await page.keyboard.press('g');
  await page.keyboard.press('l');
  await expect(page).toHaveURL(/\/loads/);
  await page.getByRole('button', { name: 'Dark theme' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await expectNoSeriousA11y(page, 'loads (dark)');
  await page.keyboard.press('?');
  await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeHidden();
});
