import { test, expect } from '@playwright/test';
import { TEACHER, asTeacher, expectNoSeriousA11y, json, problem, withSession } from './helpers';

test('unauthenticated deep link shows sign-in, then returns there after sign-in', async ({ page, context }) => {
  await page.goto('/nowhere?x=1');
  await expect(page).toHaveURL(/\/sign-in\?next=%2Fnowhere%3Fx%3D1/);
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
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
  await expect(page).toHaveURL(/localhost:5173\/class$/); // the mock login returns the teacher
});

test('sign-in lands on the role home: teacher on Class live, student on Workspaces', async ({ page, context }) => {
  await page.route('**/api/auth/login', (r) => r.fulfill(json(TEACHER)));
  await page.goto('/sign-in');
  await expect(page.getByText('Demo: student@stile.dev or admin@stile.dev')).toBeVisible();
  await page.getByLabel('Email').fill('admin@stile.dev');
  await page.getByLabel('Password').fill('stile-demo-2026');
  await withSession(context);
  await asTeacher(page);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page).toHaveURL(/\/class$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Class live' })).toBeVisible();
  const nav = page.getByRole('navigation', { name: 'Main' });
  await expect(nav.getByRole('link')).toHaveText(['Class live', 'Skills report', 'Problem templates']);
  // A student-only screen sends the teacher back home.
  await page.goto('/solver');
  await expect(page).toHaveURL(/\/class$/);
});

test('student sees only Workspaces and Solver, and g-keys navigate', async ({ page, context }) => {
  await withSession(context);
  await page.goto('/');
  await expect(page).toHaveURL(/\/workspaces$/);
  const nav = page.getByRole('navigation', { name: 'Main' });
  await expect(nav.getByRole('link')).toHaveText(['Workspaces', 'Solver']);
  await page.goto('/templates');
  await expect(page).toHaveURL(/\/workspaces$/);
  await page.keyboard.press('g');
  await page.keyboard.press('s');
  await expect(page).toHaveURL(/\/solver\?w=3$/);
  await expect(page.getByRole('link', { name: 'Solver' })).toHaveAttribute('aria-current', 'page');
});

test('wrong password shows the error copy', async ({ page }) => {
  await page.route('**/api/auth/login', (r) => r.fulfill(problem(401, 'Email or password is incorrect.')));
  await page.goto('/sign-in');
  await page.getByLabel('Email').fill('admin@example.com');
  await page.getByLabel('Password').fill('nope');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText('Email or password is wrong.');
});

test('rate limit and unreachable server show their copy', async ({ page }) => {
  await page.route('**/api/auth/login', (r) => r.fulfill(problem(429, 'Try again in 60 seconds.')));
  await page.goto('/sign-in');
  await page.getByLabel('Email').fill('admin@example.com');
  await page.getByLabel('Password').fill('x');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText('Too many attempts. Try again in 60 seconds.');
  await page.unroute('**/api/auth/login');
  await page.route('**/api/auth/login', (r) => r.abort('failed'));
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText("Can't reach the server. Check your connection and try again.");
});

test('sign out via the user menu (keyboard)', async ({ page, context }) => {
  await withSession(context);
  await page.goto('/workspaces');
  const menu = page.getByRole('button', { name: /Demo Student/ });
  await menu.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menuitem', { name: 'Sign out' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(menu).toBeFocused();
  await page.keyboard.press('Enter');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/sign-in/);
});
