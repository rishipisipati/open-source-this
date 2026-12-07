import { test, expect } from './fixtures';

test('unauthenticated visit redirects to sign-in and signs in', async ({ page, baseURL }) => {
  await page.goto('/tests');
  await expect(page).toHaveURL(/\/sign-in$/);
  await expect(page.getByText('Flaky tests, with proof.')).toBeVisible();
  await expect(page.getByLabel('Email')).toBeFocused();
  await page.getByLabel('Email').fill('admin@heisen.local');
  await page.getByLabel('Password', { exact: true }).fill('heisen-demo');
  await page.getByRole('button', { name: 'Show password' }).click();
  await expect(page.getByLabel('Password', { exact: true })).toHaveAttribute('type', 'text');
  // Prism sets no cookie; emulate the server's Set-Cookie before submitting.
  await page.context().addCookies([{ name: 'heisen_session', value: 'e2e', url: baseURL! }]);
  await page.getByLabel('Password', { exact: true }).press('Enter');
  // Returns to the last visited screen.
  await expect(page).toHaveURL(/\/tests$/);
  await expect(page.getByRole('heading', { name: 'Tests', level: 1 })).toBeVisible();
});

test('wrong password shows the inline error and refocuses email', async ({ page }) => {
  await page.route('**/api/v1/auth/session', (r) =>
    r.fulfill({
      status: 401,
      contentType: 'application/problem+json',
      body: JSON.stringify({ type: 'about:blank', title: 'Unauthorized', status: 401, request_id: 'x' }),
    }),
  );
  await page.goto('/sign-in');
  await page.getByLabel('Email').fill('admin@heisen.local');
  await page.getByLabel('Password', { exact: true }).fill('nope');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText('Email or password is wrong.');
  await expect(page.getByLabel('Email')).toBeFocused();
});

test('rate limited and network errors use the spec copy', async ({ page }) => {
  let n = 0;
  await page.route('**/api/v1/auth/session', (r) =>
    n++ === 0
      ? r.fulfill({
          status: 429,
          headers: { 'Retry-After': '60' },
          contentType: 'application/problem+json',
          body: JSON.stringify({ type: 'about:blank', title: 'Too many', status: 429, request_id: 'x' }),
        })
      : r.abort(),
  );
  await page.goto('/sign-in');
  await page.getByLabel('Email').fill('a@b.co');
  await page.getByLabel('Password', { exact: true }).fill('x');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText('Too many attempts. Try again in 60 seconds.');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText(
    "Can't reach the Heisen server. Check your connection and retry.",
  );
});
