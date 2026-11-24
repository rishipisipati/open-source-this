import { test, expect, type Page } from '@playwright/test';

// Smoke test against a REAL running stack (API + DB + SPA served same-origin, WS proxied).
// Env: SMOKE_BASE_URL (web origin serving the SPA and /api), SMOKE_EMAIL, SMOKE_PASSWORD.
// Writes: creates one persona (then deletes it) and makes one sim call via the typed `say` control.
// If the server is in local mode, it is switched to sim for the call and switched back at the end.
const EMAIL = process.env.SMOKE_EMAIL ?? 'admin@zeromemory.dev';
const PASSWORD = process.env.SMOKE_PASSWORD ?? 'zeromemory-demo-2026';

// One entry per screen: [nav link label or null to goto path, path, h1 (string or pattern)].
const ROUTES: [string | null, string, string | RegExp][] = [
  [null, '/', /.+/],
  ['Personas', '/personas', 'Personas'],
  ['Voices', '/voices', 'Voices'],
  ['The Vow', '/vow', 'The Vow'],
  ['Engines', '/engines', 'Engines'],
  ['Call', '/', /.+/],
];

async function settled(page: Page) {
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0, { timeout: 15_000 });
  await expect(page.locator('[data-state="error"]:visible')).toHaveCount(0);
}

test('sign in, walk every screen, create a persona, one sim call, sign out', async ({ page }) => {
  const pageErrors: string[] = [];
  page.on('pageerror', (e) => pageErrors.push(e.message));

  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Enter, and be forgotten.' })).toBeVisible();
  await page.getByLabel('Email').fill(EMAIL);
  await page.getByLabel('Password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('button', { name: /Demo Admin|Account/ })).toBeVisible();

  for (const [nav, path, heading] of ROUTES) {
    if (nav) await page.getByRole('link', { name: nav, exact: true }).click();
    else await page.goto(path);
    await expect(page).toHaveURL(new RegExp(`${path === '/' ? '/(\\?.*)?' : path}$`));
    await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
    await settled(page);
  }

  // Sim mode for the call (no models in CI).
  await page.getByRole('link', { name: 'Engines', exact: true }).click();
  await settled(page);
  const wasLocal = (await page.getByRole('radio', { name: 'Local' }).getAttribute('aria-checked')) === 'true';
  if (wasLocal) {
    const put = page.waitForResponse((r) => r.url().endsWith('/api/engines/mode'));
    await page.getByRole('radio', { name: 'Sim' }).click();
    expect((await put).ok()).toBe(true);
    await expect(page.getByTestId('sim-banner')).toBeVisible();
  }

  // ---------------------------------------------------------------- WRITE ACTION: create a persona
  const name = `Smoke vessel ${Date.now()}`;
  await page.getByRole('link', { name: 'Personas', exact: true }).click();
  await settled(page);
  await page.getByRole('button', { name: /New vessel/ }).first().click();
  const drawer = page.getByRole('dialog', { name: 'New vessel' });
  await drawer.getByLabel('Name').fill(name);
  await drawer.getByLabel('System prompt').fill('You are a smoke test. Reply in one short sentence.');
  await expect(drawer.getByLabel('Model')).not.toHaveValue('');
  const create = page.waitForResponse((r) => r.url().endsWith('/api/personas') && r.request().method() === 'POST');
  await drawer.getByRole('button', { name: /Save/ }).click();
  expect((await create).status()).toBe(201);
  await expect(page.getByRole('row', { name: new RegExp(name) })).toBeVisible();

  // ---------------------------------------------------------------- ONE SIM CALL via `say`
  await page.getByRole('row', { name: new RegExp(name) }).getByRole('button', { name: 'Test call' }).click();
  await expect(page.getByRole('heading', { level: 1, name })).toBeVisible();
  const status = page.getByTestId('call-status');
  await expect(status).toHaveText(/Listening\.|is speaking/, { timeout: 15_000 });
  await expect(status).toHaveText('Listening.', { timeout: 20_000 }); // after the greeting, if any
  await page.getByLabel('Type to the vessel').fill('Hello. What do you remember?');
  await page.getByRole('button', { name: 'Say' }).click();
  await expect(page.getByTestId('captions')).toContainText('Hello. What do you remember?', { timeout: 15_000 });
  await expect(page.getByTestId('agent-caption').last()).not.toBeEmpty({ timeout: 20_000 });
  await page.getByRole('button', { name: /Hang up and forget/ }).click();
  await expect(page.getByTestId('captions')).toBeEmpty();
  await expect(page.getByTestId('absolution').getByRole('heading', { name: 'Forgotten.' })).toBeVisible({ timeout: 10_000 });
  await expect(page.getByTestId('absolution')).toContainText('Turns');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('absolution')).toHaveCount(0, { timeout: 15_000 });

  // The Vow counts the wipe; no call is open.
  await page.getByRole('link', { name: 'The Vow', exact: true }).click();
  await expect(page.getByText('No call is open. The server holds nothing.')).toBeVisible({ timeout: 10_000 });

  // Cleanup: delete the persona, restore the mode.
  await page.getByRole('link', { name: 'Personas', exact: true }).click();
  await settled(page);
  await page.getByRole('row', { name: new RegExp(name) }).getByRole('button', { name: 'Edit' }).click();
  await page.getByRole('dialog', { name: `Edit ${name}` }).getByRole('button', { name: 'Delete' }).click();
  const del = page.waitForResponse((r) => /\/api\/personas\/\d+$/.test(r.url()) && r.request().method() === 'DELETE');
  await page.getByRole('dialog', { name: `Delete ${name}?` }).getByRole('button', { name: 'Delete' }).click();
  expect((await del).status()).toBe(204);
  if (wasLocal) {
    await page.getByRole('link', { name: 'Engines', exact: true }).click();
    await settled(page);
    await page.getByRole('radio', { name: 'Local' }).click();
    await expect(page.getByTestId('sim-banner')).toHaveCount(0);
  }

  await page.getByRole('button', { name: /Demo Admin|Account/ }).click();
  const logout = page.waitForResponse((r) => r.url().endsWith('/api/auth/logout'));
  await page.getByRole('menuitem', { name: 'Sign out' }).click();
  expect((await logout).status()).toBe(204);
  await expect(page.getByRole('heading', { name: 'Enter, and be forgotten.' })).toBeVisible();
  await page.goto('/');
  await expect(page).toHaveURL(/\/sign-in/);

  expect(pageErrors).toEqual([]);
});
