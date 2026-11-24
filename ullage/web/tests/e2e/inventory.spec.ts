import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, problem, withSession } from './helpers';

test.beforeEach(async ({ context }) => withSession(context));

test('inventory table, filters, site drawer and create load', async ({ page }) => {
  await page.goto('/inventory');
  const row = page.getByRole('row', { name: /Northgate/ });
  await expect(row).toBeVisible();
  await expect(row).toContainText('3,150');
  await expect(row.getByText('RUNOUT 3 h')).toBeVisible();
  await expect(page.getByText('Runout < 12 h')).toBeVisible();
  await expectNoSeriousA11y(page, 'inventory');

  // product filter sends the query param
  const req = page.waitForRequest((r) => r.url().includes('/api/inventory') && r.url().includes('product=diesel'));
  await page.getByRole('radio', { name: 'Diesel' }).click();
  await req;

  // keyboard: focus first row, Enter opens the drawer
  await row.focus();
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: 'Northgate', exact: true });
  await expect(drawer).toBeVisible();
  await expect(drawer.getByText('Why this runout time')).toBeVisible();
  await expect(drawer.getByText('- 995 gal/h')).toBeVisible();
  await expectNoSeriousA11y(page, 'inventory drawer');

  const create = page.waitForRequest((r) => r.url().endsWith('/api/loads') && r.method() === 'POST');
  await drawer.getByRole('button', { name: 'Create load' }).click();
  const body = (await create).postDataJSON();
  expect(body).toEqual({ product_id: 1, drops: [{ site_id: 12 }] });
  await expect(page.getByTestId('toast')).toContainText('L-1042 created');
  await page.keyboard.press('Escape');
  await expect(drawer).toBeHidden();
});

test('inventory empty and error states', async ({ page }) => {
  await page.route('**/api/inventory*', (r) =>
    r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ as_of: '2026-11-23T06:00:00Z', summary: { runout_lt_12h: 0, in_reorder_window: 0, healthy: 0 }, rows: [] }) }),
  );
  await page.goto('/inventory');
  await expect(page.getByText('No tank readings yet. Open Setup and step the simulator to generate readings.')).toBeVisible();
  await page.unroute('**/api/inventory*');
  await page.route('**/api/inventory*', (r) => r.fulfill(problem(500, 'Database unavailable.')));
  await page.reload();
  await expect(page.getByRole('alert')).toContainText("Couldn't load inventory. Database unavailable.");
  await page.unroute('**/api/inventory*');
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(page.getByRole('row', { name: /Northgate/ })).toBeVisible();
});
