import { test, expect, axe, POLICY } from './fixtures';

test('shell: nav, g-chords, palette, theme, axe on Overview', async ({ authed: page }) => {
  await page.goto('/overview');
  await expect(page.getByRole('heading', { level: 1, name: 'Overview' })).toBeVisible();
  await expect(page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Overview' })).toHaveAttribute('aria-current', 'page');
  await expect(page.getByRole('heading', { name: 'Sign-ins, last 24 hours' })).toBeVisible();
  await expect(page.getByRole('img', { name: /Stacked bar chart/ })).toBeVisible();
  await expect(page.getByText(/Draft has \d+ change/)).toBeVisible();
  await expect(page.getByRole('table', { name: 'Recent denials' }).getByRole('row')).toHaveCount(2);
  await axe(page, 'overview');

  await page.getByRole('button', { name: /Why\? .* denied/ }).first().click();
  await expect(page.getByRole('dialog', { name: /Why .* was denied/ }).getByRole('list', { name: 'Decision trace' })).toBeVisible();
  await page.keyboard.press('Escape');

  await page.keyboard.press('g');
  await page.keyboard.press('a');
  await expect(page).toHaveURL(/\/apps$/);
  await page.keyboard.press('g');
  await page.keyboard.press('l');
  await expect(page).toHaveURL(/\/policies$/);

  await page.keyboard.press('Control+k');
  const pal = page.getByRole('dialog', { name: 'Command palette' });
  await expect(pal).toBeVisible();
  await page.keyboard.type('payr');
  await expect(pal.getByRole('option', { name: /Payroll policy/ })).toBeVisible();
  await expect(pal.getByRole('status')).toHaveText(/\d+ results/);
  await axe(page, 'palette');
  await page.keyboard.press('Escape');
  await expect(pal).toBeHidden();

  await page.getByRole('button', { name: /^Theme: System/ }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  await page.getByRole('button', { name: /^Theme: Light/ }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.waitForTimeout(400); // let colour transitions settle after the theme switch
  await axe(page, 'overview-dark');
});

test('people: search, drawer tabs, suspend modal, create with initial password', async ({ authed: page }) => {
  await page.goto('/people');
  const table = page.getByRole('table', { name: 'People' });
  await expect(table.getByRole('row', { name: /Dana Okafor/ })).toBeVisible();
  await axe(page, 'people');

  await page.keyboard.press('/');
  await expect(page.getByLabel('Search people')).toBeFocused();
  const req = page.waitForRequest((r) => r.url().includes('/api/v1/users?') && r.url().includes('q=dana'));
  await page.keyboard.type('dana');
  await req;

  await table.getByRole('button', { name: 'Dana Okafor' }).click();
  await expect(page).toHaveURL(/user=/);
  const drawer = page.getByRole('dialog');
  await expect(drawer.getByRole('tab', { name: 'Profile' })).toHaveAttribute('aria-selected', 'true');
  await expect(drawer.getByLabel('Email')).toHaveValue(/@example\.com/);
  await axe(page, 'person-drawer');
  await drawer.getByRole('tab', { name: 'Apps' }).click();
  await expect(drawer.getByText('Apps this person can reach')).toBeVisible();
  await drawer.getByRole('button', { name: 'Why?' }).first().click();
  await expect(drawer.getByRole('list', { name: 'Decision trace' })).toBeVisible();
  await drawer.getByRole('tab', { name: 'Activity' }).click();
  await expect(drawer.getByRole('button', { name: 'Show trace' }).first()).toBeVisible();
  await drawer.getByRole('button', { name: 'Suspend' }).click();
  const confirm = page.getByRole('alertdialog', { name: /^Suspend .*\?$/ });
  await expect(confirm).toContainText('will be signed out and denied everywhere until you activate their account.');
  await expect(confirm.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await confirm.getByRole('button', { name: 'Suspend' }).click();
  await expect(page.getByRole('status').filter({ hasText: /suspended\./ })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page).not.toHaveURL(/user=/);

  await page.getByRole('button', { name: 'New person' }).click();
  const dlg = page.getByRole('dialog', { name: 'New person' });
  await dlg.getByLabel('Name').fill('Ada Lovelace');
  await dlg.getByLabel('Email').fill('not-an-email');
  await dlg.getByRole('button', { name: 'Create person' }).click();
  await expect(dlg.getByText('Enter an email address like name@company.com.')).toBeVisible();
  await dlg.getByLabel('Email').fill('ada@example.com');
  await dlg.getByLabel('Department').fill('Engineering');
  await expect(dlg.getByLabel('Initial password')).toBeVisible();
  await dlg.getByLabel('Initial password').fill('a-very-long-password');
  const post = page.waitForRequest((r) => r.url().endsWith('/api/v1/users') && r.method() === 'POST');
  await dlg.getByRole('button', { name: 'Create person' }).click();
  expect((await post).postDataJSON()).toMatchObject({ email: 'ada@example.com', password: 'a-very-long-password' });
  await expect(page.getByText('Person created.')).toBeVisible();
});

test('groups: add a member and remove one', async ({ authed: page }) => {
  await page.goto('/groups');
  await expect(page).toHaveURL(/\/groups\/[0-9a-f-]+$/);
  await expect(page.getByRole('heading', { level: 2, name: 'Contractors' })).toBeVisible();
  await axe(page, 'groups');
  await page.keyboard.press('a');
  const box = page.getByRole('combobox', { name: 'Add members' });
  await expect(box).toBeFocused();
  // The mock's only person is already a member (the picker hides members), so offer a non-member.
  await page.route('**/api/v1/users?*', (r) =>
    r.fulfill({ json: { items: [{ id: '01930a6e-0000-7000-8000-000000000077', email: 'lee@example.com', display_name: 'Lee Park', department: 'Sales', country: 'US', status: 'active', is_admin: false, factors: [], last_signin_at: null }], total: 1, next_cursor: null } }),
  );
  await box.fill('lee');
  await page.getByRole('option', { name: /Lee Park/ }).click();
  await expect(page.getByRole('button', { name: 'Remove Lee Park' })).toBeVisible();
  const add = page.waitForRequest((r) => r.url().includes('/members') && r.method() === 'POST');
  await page.getByRole('button', { name: /^Add \d/ }).click();
  expect((await add).postDataJSON().user_ids.length).toBeGreaterThan(0);
  await expect(page.getByText(/Added \d+ (person|people) to Contractors\./)).toBeVisible();

  await page.getByRole('button', { name: /Remove Dana Okafor from Contractors/ }).click();
  const m = page.getByRole('alertdialog');
  await expect(m).toContainText('They lose access to apps assigned only through this group.');
  await m.getByRole('button', { name: 'Remove' }).click();
  await expect(page.getByText('Removed Dana Okafor.')).toBeVisible();

  await page.getByRole('tab', { name: /Apps/ }).click();
  await expect(page.getByLabel('Assign app')).toBeVisible();
});

test('apps: create shows the secret once; Done needs the checkbox', async ({ authed: page }) => {
  await page.goto('/apps');
  await expect(page.getByRole('list', { name: 'Registered apps' }).getByRole('listitem')).not.toHaveCount(0);
  await axe(page, 'apps');
  await page.keyboard.press('n');
  const dlg = page.getByRole('dialog', { name: 'New app' });
  await dlg.getByLabel('Name').fill('Expenses');
  await dlg.getByLabel('Redirect URIs').fill('ftp://bad');
  await dlg.getByRole('button', { name: 'Create app' }).click();
  await expect(dlg.getByText('Redirect URIs must start with https:// (or http://localhost).')).toBeVisible();
  await dlg.getByLabel('Redirect URIs').fill('https://expenses.example.com/cb\nhttp://localhost:3000/cb');
  await dlg.getByRole('button', { name: 'Create app' }).click();
  const secret = page.getByRole('alertdialog', { name: 'Save your client secret' });
  await expect(secret).toContainText('This is the only time Lintel shows this secret. Store it now.');
  await expect(secret.getByTestId('client-secret')).not.toBeEmpty();
  const done = secret.getByRole('button', { name: 'Done' });
  await expect(done).toHaveAttribute('aria-disabled', 'true');
  await axe(page, 'app-secret');
  await secret.getByLabel('I saved the secret').check();
  await done.click();
  await expect(secret).toBeHidden();

  await page.getByRole('button', { name: 'Payroll', exact: true }).click();
  const drawer = page.getByRole('dialog', { name: 'Payroll' });
  await expect(drawer.getByText('Client ID')).toBeVisible();
  await axe(page, 'app-drawer');
  const patch = page.waitForRequest((r) => r.method() === 'PATCH' && r.url().includes('/api/v1/apps/'));
  await drawer.getByRole('button', { name: 'Save' }).click();
  await patch;
  await expect(page.getByText('Changes saved.')).toBeVisible();
});

test('policies list opens the studio', async ({ authed: page }) => {
  await page.goto('/policies');
  await expect(page.getByRole('table', { name: 'Policies' }).getByRole('row', { name: /Payroll policy/ })).toBeVisible();
  await axe(page, 'policies');
  await page.getByRole('link', { name: 'Payroll policy' }).click();
  await expect(page).toHaveURL(new RegExp(`/policies/${POLICY}$`));
});
