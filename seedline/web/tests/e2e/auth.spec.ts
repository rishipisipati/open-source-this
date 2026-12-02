import { test, expect, addSession, problem } from './fixtures';

test.describe('sign-in', () => {
  test('signs in and lands on Overview', async ({ page }) => {
    await page.goto('/');
    await expect(page.getByRole('form', { name: 'Sign in' })).toBeVisible();
    await expect(page.getByText('Affiliate ops you can explain.')).toBeVisible();
    await page.getByLabel('Email').fill('demo@seedline.dev');
    await page.getByLabel('Password').fill('seedline-demo');
    await addSession(page); // stands in for the Set-Cookie the real API sends
    const login = page.waitForRequest((r) => r.url().endsWith('/api/v1/auth/login') && r.method() === 'POST');
    await page.getByRole('button', { name: 'Sign in' }).click();
    expect((await login).postDataJSON()).toEqual({ email: 'demo@seedline.dev', password: 'seedline-demo' });
    await expect(page.getByRole('heading', { level: 1, name: 'Overview' })).toBeVisible();
    await expect(page).toHaveURL(/#\/overview/);
  });

  test('wrong credentials show the inline error and refocus email', async ({ page }) => {
    await page.route('**/api/v1/auth/login', (r) => r.fulfill(problem(401, 'Unauthorized')));
    await page.goto('/#/sign-in');
    await page.getByLabel('Email').fill('demo@seedline.dev');
    await page.getByLabel('Password').fill('nope');
    await page.getByLabel('Password').press('Enter');
    await expect(page.getByRole('alert')).toHaveText('Email or password is incorrect. Check both and try again.');
    await expect(page.getByLabel('Email')).toBeFocused();
  });

  test('unreachable API shows the network message', async ({ page }) => {
    await page.route('**/api/v1/auth/login', (r) => r.abort('connectionrefused'));
    await page.goto('/#/sign-in');
    await page.getByLabel('Email').fill('demo@seedline.dev');
    await page.getByLabel('Password').fill('x');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page.getByRole('alert')).toHaveText("Can't reach the Seedline API. Check that the server is running.");
  });
});
