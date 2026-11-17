import { expect, signInCookie, test } from './fixtures';

test.describe('sign-in', () => {
  test('unauthenticated users land on sign-in', async ({ page }) => {
    await page.goto('/classes');
    await expect(page).toHaveURL(/\/sign-in/);
    await expect(page.getByRole('heading', { level: 1, name: 'Cairn' })).toBeVisible();
    await expect(page.getByLabel('Email')).toHaveAttribute('autocomplete', 'username');
    await expect(page.getByLabel('Password')).toHaveAttribute('autocomplete', 'current-password');
  });

  test('validates on submit and shows the credential error', async ({ page }) => {
    await page.goto('/sign-in');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page.getByText('Enter your email.')).toBeVisible();
    await page.route('**/api/v1/auth/login', (r) =>
      r.fulfill({ status: 401, contentType: 'application/problem+json', body: JSON.stringify({ type: 'urn:cairn:problem:invalid-credentials', title: 'x', status: 401 }) }),
    );
    await page.getByRole('button', { name: 'Use demo teacher' }).click();
    await expect(page.getByLabel('Email')).toHaveValue('teacher@cairn.test');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page.getByRole('alert')).toHaveText('Email or password is not right. Check them and try again.');
  });

  test('network failure copy', async ({ page }) => {
    await page.goto('/sign-in');
    await page.route('**/api/v1/auth/login', (r) => r.abort('connectionrefused'));
    await page.getByRole('button', { name: 'Use demo teacher' }).click();
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page.getByRole('alert')).toHaveText('Cannot reach the Cairn server. Check that it is running, then try again.');
  });

  test('signs in and redirects to the class overview', async ({ page }) => {
    await page.goto('/sign-in');
    await page.getByLabel('Email').fill('teacher@cairn.test');
    await page.getByLabel('Password').fill('cairn-demo-2026');
    await signInCookie(page); // what the real server's Set-Cookie does
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page).toHaveURL(/\/classes\/[0-9a-f-]+/);
    await expect(page.getByRole('heading', { level: 1, name: 'Room 204' })).toBeVisible();
    await expect(page.getByRole('navigation', { name: 'Main' }).getByText('Dana Reyes')).toBeVisible();
  });
});
