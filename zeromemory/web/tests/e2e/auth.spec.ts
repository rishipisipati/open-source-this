import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, problem, withSession } from './helpers';

test('unauthenticated deep link shows sign-in, then returns there after sign-in', async ({ page, context }) => {
  await page.goto('/nowhere?x=1');
  await expect(page).toHaveURL(/\/sign-in\?next=%2Fnowhere%3Fx%3D1/);
  await expect(page.getByRole('heading', { name: 'Enter, and be forgotten.' })).toBeVisible();
  await expect(page.getByLabel('Email')).toBeFocused();
  await expectNoSeriousA11y(page, 'sign-in');

  await page.getByLabel('Email').fill('admin@example.com');
  await page.getByLabel('Password').fill('correct-horse-battery');
  // The real API sets an HttpOnly cookie on 200; Prism can't, so emulate it.
  await withSession(context);
  await page.getByLabel('Password').press('Enter');
  await expect(page).toHaveURL(/\/nowhere\?x=1$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Page not found' })).toBeVisible();
  await expect(page).toHaveTitle(/Not found/);
});

test('next= never redirects off-site', async ({ page, context }) => {
  await page.goto('/sign-in?next=//evil.example');
  await page.getByLabel('Email').fill('admin@example.com');
  await page.getByLabel('Password').fill('correct-horse-battery');
  await withSession(context);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page).toHaveURL(/localhost:5173\/$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Brother Null' })).toBeVisible();
});

test('wrong password shows the error copy', async ({ page }) => {
  await page.route('**/api/auth/login', (r) => r.fulfill(problem(401, 'Email or password is incorrect.')));
  await page.goto('/sign-in');
  await page.getByLabel('Email').fill('admin@example.com');
  await page.getByLabel('Password').fill('nope');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText('That email and password do not match. Try again.');
});

test('rate limit and unreachable server show their copy', async ({ page }) => {
  await page.route('**/api/auth/login', (r) => r.fulfill(problem(429, 'Try again in 60 seconds.')));
  await page.goto('/sign-in');
  await page.getByLabel('Email').fill('admin@example.com');
  await page.getByLabel('Password').fill('x');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText('Too many attempts. Wait a minute and try again.');
  await page.unroute('**/api/auth/login');
  await page.route('**/api/auth/login', (r) => r.abort('failed'));
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText("Can't reach the server. Check your connection and retry.");
});

test('sign out via the user menu (keyboard)', async ({ page, context }) => {
  await withSession(context);
  await page.goto('/');
  const menu = page.getByRole('button', { name: /Demo Admin/ });
  await menu.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menuitem', { name: 'Sign out' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(menu).toBeFocused();
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/sign-in/);
});
