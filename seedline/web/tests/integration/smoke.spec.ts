import { test, expect, type Page } from '@playwright/test';

// Walks every screen against the real API. Makes only reversible writes:
// approve + undo one pending request (if any), save a rule draft then discard it.
const EMAIL = process.env.SMOKE_EMAIL ?? 'demo@seedline.dev';
const PASSWORD = process.env.SMOKE_PASSWORD ?? 'seedline-demo';

const apiOk = (page: Page, path: RegExp, method = 'GET') =>
  page.waitForResponse((r) => path.test(new URL(r.url()).pathname) && r.request().method() === method, { timeout: 20_000 });

async function go(page: Page, name: RegExp, h1: RegExp) {
  await page.getByRole('navigation', { name: 'Primary' }).getByRole('link', { name }).click();
  await expect(page.getByRole('heading', { level: 1, name: h1 })).toBeVisible();
}

test('sign in, walk every screen, make reversible writes', async ({ page }) => {
  const serverErrors: string[] = [];
  page.on('response', (r) => {
    if (r.url().includes('/api/') && r.status() >= 500) serverErrors.push(`${r.status()} ${r.request().method()} ${r.url()}`);
  });
  page.on('pageerror', (e) => serverErrors.push(`pageerror: ${e.message}`));

  // Sign-in
  await page.goto('/');
  await expect(page.getByRole('form', { name: 'Sign in' })).toBeVisible();
  await page.getByLabel('Email').fill(EMAIL);
  await page.getByLabel('Password').fill(PASSWORD);
  const login = apiOk(page, /\/api\/v1\/auth\/login$/, 'POST');
  await page.getByRole('button', { name: 'Sign in' }).click();
  expect((await login).status(), 'login should succeed with the demo credentials').toBe(200);

  // Overview
  await expect(page.getByRole('heading', { level: 1, name: 'Overview' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Key metrics' }).or(page.getByText(/^No activity yet\./))).toBeVisible();
  await expect(page.getByText(/^Couldn't load/)).toHaveCount(0);

  // Requests: approve the first pending request, then undo it.
  const list = apiOk(page, /\/api\/v1\/requests$/);
  await go(page, /^Requests/, /^Requests$/);
  expect((await list).status()).toBe(200);
  const grid = page.getByRole('grid', { name: 'Pending sample requests' });
  await expect(grid.or(page.getByText(/^Inbox zero\./))).toBeVisible();
  if (await grid.isVisible()) {
    await grid.getByRole('row').nth(1).click();
    const detail = page.getByRole('complementary', { name: 'Request detail' });
    await expect(detail.getByRole('heading', { level: 3, name: 'Verdict trace' })).toBeVisible();
    const decided = apiOk(page, /\/api\/v1\/requests\/\d+\/decision$/, 'POST');
    await detail.getByRole('button', { name: /^Approve/ }).click();
    const res = await decided;
    if (res.status() === 200) {
      await expect(page.getByText(/^Approved @.+\.$/).last()).toBeVisible();
      const reverted = apiOk(page, /\/api\/v1\/requests\/\d+\/decision$/, 'POST');
      await page.getByRole('button', { name: 'Undo' }).click();
      expect((await reverted).status()).toBe(200);
    } else {
      expect(res.status(), 'a decision may only fail with 409 (stock/state)').toBe(409);
    }
  }

  // Rules: replay runs server-side; save a draft, then discard it.
  const rules = apiOk(page, /\/api\/v1\/rules$/);
  await go(page, /^Rules/, /Sample approval/);
  expect((await rules).status()).toBe(200);
  await expect(page.getByRole('table', { name: /Live versus draft/ })).toBeVisible();
  const replay = apiOk(page, /\/api\/v1\/rules\/replay$/, 'POST');
  await page.getByRole('button', { name: /^Add rule/ }).first().click();
  expect((await replay).status()).toBe(200);
  const saved = apiOk(page, /\/api\/v1\/rules\/draft$/, 'PUT');
  await page.getByRole('button', { name: 'Save draft' }).click();
  expect((await saved).status()).toBe(200);
  await expect(page.getByText(/^Saved draft v\d+\.$/)).toBeVisible();
  const discarded = apiOk(page, /\/api\/v1\/rules\/draft$/, 'DELETE');
  await page.getByRole('button', { name: 'Discard' }).click();
  expect((await discarded).status()).toBe(204);
  await expect(page.getByText(/^Draft discarded\./)).toBeVisible();

  // Creators: open the drawer for the first row.
  const creators = apiOk(page, /\/api\/v1\/creators$/);
  await go(page, /^Creators/, /^Creators$/);
  expect((await creators).status()).toBe(200);
  const table = page.getByRole('grid', { name: 'Creators' });
  await expect(table.or(page.getByText(/^No creators/))).toBeVisible();
  if (await table.isVisible()) {
    await table.getByRole('row').nth(1).click();
    const drawer = page.getByRole('complementary', { name: 'Creator details' });
    await expect(drawer.getByRole('heading', { name: 'ROI breakdown' })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(drawer).toHaveCount(0);
  }

  // Outreach: live audience count for a new campaign.
  const campaigns = apiOk(page, /\/api\/v1\/campaigns$/);
  await go(page, /^Outreach/, /^Outreach$/);
  expect((await campaigns).status()).toBe(200);
  const count = apiOk(page, /\/api\/v1\/campaigns\/audience-preview$/, 'POST');
  await page.getByRole('button', { name: /New campaign/ }).first().click();
  expect((await count).status()).toBe(200);
  await expect(page.getByTestId('audience-count')).toHaveText(/^[\d,]+ creators? match(es)?$/);

  // Back to Overview via keyboard chord.
  await page.locator('body').click({ position: { x: 5, y: 5 } });
  await page.keyboard.press('g');
  await page.keyboard.press('o');
  await expect(page.getByRole('heading', { level: 1, name: 'Overview' })).toBeVisible();

  expect(serverErrors).toEqual([]);
});
