import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession } from './helpers';

test.beforeEach(async ({ context }) => withSession(context));

test('best buy ranks options and shows the why drawer', async ({ page }) => {
  await page.goto('/best-buy');
  await expect(page.getByText('Choose a product and a site to rank terminals.')).toBeVisible();
  await page.getByLabel('Destination site').selectOption('12');
  const row = page.getByRole('row', { name: /Terminal Brook/ });
  await expect(row).toContainText('$2.5869/gal');
  await expect(row).toContainText('Best buy');
  await expectNoSeriousA11y(page, 'best buy');

  await row.getByRole('button', { name: /Why/ }).click();
  const drawer = page.getByRole('dialog', { name: /Why Terminal Brook/ });
  await expect(drawer).toContainText('2.3417 rack + 0.0612 freight (84 km) + 0.1840 tax = 2.5869');
  await expectNoSeriousA11y(page, 'best buy why');
  await page.keyboard.press('Escape');

  const create = page.waitForRequest((r) => r.url().endsWith('/api/loads') && r.method() === 'POST');
  await page.getByRole('button', { name: 'Create load from this option' }).click();
  expect((await create).postDataJSON()).toEqual({ product_id: 1, terminal_id: 2, supplier_id: 1, drops: [{ site_id: 12 }] });
  await expect(page.getByTestId('toast')).toContainText('L-1042 created from Terminal Brook');
});

test('best buy shows the no-allocation state', async ({ page }) => {
  await page.route('**/api/best-buy*', (r) =>
    r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ as_of: '2026-11-23T06:00:00Z', product_id: 1, site_id: 12, gallons: 9000, options: [] }) }),
  );
  await page.goto('/best-buy?product=1&site=12');
  await expect(page.getByText('No terminal can supply this product with allocation left. Review contracts in Setup.')).toBeVisible();
});
