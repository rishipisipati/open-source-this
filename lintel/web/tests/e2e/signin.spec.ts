import { test, expect, axe } from './fixtures';

test('unauthenticated visit redirects to sign-in; good credentials land on Overview', async ({ page, context, baseURL }) => {
  await page.goto('/people');
  await expect(page).toHaveURL(/\/signin\?next=%2Fpeople/);
  await expect(page.getByRole('heading', { name: 'Sign in to Lintel' })).toBeVisible();
  await expect(page.getByLabel('Email')).toBeFocused();
  await axe(page, 'signin');

  // The real API sets the session cookie on login; emulate that on top of the mock's response.
  await page.route('**/api/v1/auth/login', async (route) => {
    const res = await route.fetch();
    await context.addCookies([{ name: 'lintel_session', value: 'test', url: baseURL! }]);
    await route.fulfill({ response: res });
  });
  await page.getByLabel('Email').fill('priya.nair@example.com');
  await page.getByLabel('Password').fill('correct horse battery staple');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page).toHaveURL(/\/people$/);
  await expect(page.getByRole('heading', { level: 1, name: 'People' })).toBeVisible();
});

test('wrong credentials show the 401 copy and refocus Password', async ({ page }) => {
  await page.route('**/api/v1/auth/login', (route) => route.continue({ headers: { ...route.request().headers(), prefer: 'code=401' } }));
  await page.goto('/signin');
  await page.getByLabel('Email').fill('priya.nair@example.com');
  await page.getByLabel('Password').fill('nope-nope-nope');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toHaveText("That email and password don't match. Check them and try again.");
  await expect(page.getByLabel('Password')).toBeFocused();
});

test('non-admin gets the console copy', async ({ page }) => {
  await page.route('**/api/v1/auth/login', (route) => route.continue({ headers: { ...route.request().headers(), prefer: 'code=403' } }));
  await page.goto('/signin');
  await page.getByLabel('Email').fill('sam.lee@example.com');
  await page.getByLabel('Password').fill('whatever-long-pass');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('alert')).toHaveText("This account can't use the admin console. Ask an admin to grant access.");
});

test('hosted MFA approve page posts the interaction and follows redirect_to', async ({ authed: page }) => {
  let body: unknown = null;
  await page.route('**/api/v1/auth/mfa', async (route) => {
    body = route.request().postDataJSON();
    await route.fulfill({ json: { redirect_to: '/signin?approved=1' } });
  });
  await page.goto('/signin/mfa?interaction=01930a6e-0000-7000-8000-0000000000aa');
  await expect(page.getByRole('heading', { name: "Confirm it's you" })).toBeVisible();
  await axe(page, 'mfa');
  await page.getByRole('button', { name: 'Approve sign-in' }).click();
  await expect(page).toHaveURL(/approved=1/);
  expect(body).toEqual({ interaction_id: '01930a6e-0000-7000-8000-0000000000aa' });
});
