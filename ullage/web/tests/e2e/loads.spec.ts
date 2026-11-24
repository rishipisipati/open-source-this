import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, problem, withSession } from './helpers';

test.beforeEach(async ({ context }) => withSession(context));

test('loads list, drawer and advance', async ({ page }) => {
  await page.goto('/loads');
  await expect(page.getByRole('button', { name: /Planned\s*6/ })).toBeVisible();
  const row = page.getByRole('row', { name: /L-1042/ });
  await expect(row).toContainText('Terminal Brook');
  await expectNoSeriousA11y(page, 'loads');

  await row.focus();
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: 'L-1042' });
  await expect(drawer.getByText('Status timeline')).toBeVisible();
  await expect(drawer).toContainText('$9,312.84');
  await expectNoSeriousA11y(page, 'loads drawer');
  await page.keyboard.press('Escape');

  const adv = page.waitForRequest((r) => r.url().endsWith('/api/loads/1042/advance'));
  await row.focus();
  await page.keyboard.press('a');
  expect((await adv).postDataJSON()).toEqual({ to: 'dispatched', version: 3 });
  await expect(page.getByTestId('toast').first()).toContainText('L-1042 is now Dispatched');
});

test('invalid transition shows the API message', async ({ page }) => {
  await page.route('**/api/loads/1042/advance', (r) => r.fulfill(problem(409, "L-1042 can't move to Delivered before it is Loaded.")));
  await page.goto('/loads');
  await page.getByRole('row', { name: /L-1042/ }).getByRole('button', { name: /Advance/ }).click();
  await expect(page.getByRole('alert').filter({ hasText: 'L-1042' })).toContainText("L-1042 can't move to Delivered before it is Loaded.");
});

test('status filter and empty state', async ({ page }) => {
  await page.goto('/loads');
  await page.route('**/api/loads?*', (r) =>
    r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ counts: { all: 0, planned: 0, dispatched: 0, loaded: 0, delivered: 0 }, items: [], next_cursor: null }) }),
  );
  await page.getByRole('button', { name: /^All/ }).click();
  await page.keyboard.press('2');
  await expect(page).toHaveURL(/status=planned/);
  await expect(page.getByText('No planned loads.')).toBeVisible();
  await page.keyboard.press('1');
  await expect(page.getByText('No loads yet. Place suggested loads on the Dispatch Board.')).toBeVisible();
});
