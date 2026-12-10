import { test, expect, type Page } from '@playwright/test';

// Smoke test against a REAL running stack (API + DB + SPA served same-origin).
// Env: SMOKE_BASE_URL (web origin serving the SPA and /api), SMOKE_EMAIL (teacher), SMOKE_PASSWORD,
// SMOKE_STUDENT_EMAIL (student, same demo password).
const EMAIL = process.env.SMOKE_EMAIL ?? 'admin@stile.dev';
const STUDENT_EMAIL = process.env.SMOKE_STUDENT_EMAIL ?? 'student@stile.dev';
const PASSWORD = process.env.SMOKE_PASSWORD ?? 'stile-demo-2026';

// One entry per screen: [nav link label, path, h1].
const TEACHER_ROUTES: [string, RegExp, string | RegExp][] = [
  ['Class live', /\/class$/, 'Class live'],
  ['Skills report', /\/skills$/, 'Skills report'],
  ['Problem templates', /\/templates$/, 'Problem templates'],
];
const STUDENT_ROUTES: [string, RegExp, string | RegExp][] = [
  ['Workspaces', /\/workspaces$/, 'Workspaces'],
  ['Solver', /\/solver\?w=\d+$/, /\S/],
];

async function settled(page: Page) {
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0, { timeout: 15_000 });
  await expect(page.locator('[data-state="error"]:visible')).toHaveCount(0);
}

async function signIn(page: Page, email: string, home: RegExp) {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await page.getByLabel('Email').fill(email);
  await page.getByLabel('Password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page).toHaveURL(home);
}

async function walk(page: Page, routes: [string, RegExp, string | RegExp][]) {
  for (const [nav, url, heading] of routes) {
    await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: nav, exact: true }).click();
    await expect(page).toHaveURL(url);
    await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
    await settled(page);
  }
}

async function signOut(page: Page) {
  await page.locator('[data-user-menu] > button').click();
  const logout = page.waitForResponse((r) => r.url().endsWith('/api/auth/logout'));
  await page.getByRole('menuitem', { name: 'Sign out' }).click();
  expect((await logout).status()).toBe(204);
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
}

test('teacher walks every teacher screen; student walks theirs and submits one step', async ({ page }) => {
  const pageErrors: string[] = [];
  page.on('pageerror', (e) => pageErrors.push(e.message));

  // Teacher
  await signIn(page, EMAIL, /\/class$/);
  await walk(page, TEACHER_ROUTES);
  await signOut(page);

  // Student
  await signIn(page, STUDENT_EMAIL, /\/workspaces$/);
  await walk(page, STUDENT_ROUTES);

  // ------------------------------------------------------------------ WRITE ACTION: submit a step
  const start = page.getByRole('button', { name: 'Start first problem' });
  const next = page.getByRole('button', { name: /Next problem/ });
  const input = page.getByLabel('Next line of your solution');
  await expect(start.or(next).or(input).first()).toBeVisible();
  if (await start.isVisible()) await start.click();
  else if (await next.isVisible()) await next.click();
  await expect(input).toBeVisible();
  const steps = page.getByRole('list', { name: 'Your steps' }).getByRole('listitem');
  const before = await steps.count();
  await input.fill('x = 1');
  const submit = page.waitForResponse((r) => /\/api\/problems\/\d+\/steps$/.test(r.url()) && r.request().method() === 'POST');
  await input.press('Enter');
  expect((await submit).status()).toBe(200); // any verdict is fine
  await expect(steps).toHaveCount(before + 1);
  // ----------------------------------------------------------------------------------------

  await signOut(page);
  await page.goto('/');
  await expect(page).toHaveURL(/\/sign-in/);
  expect(pageErrors).toEqual([]);
});
