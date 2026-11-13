import { test, expect } from '@playwright/test';
import { C, signIn, ready } from './helpers';

test.beforeEach(async ({ context, baseURL }) => signIn(context, baseURL));

test('cap table toggles view and time-travels with as-of', async ({ page }) => {
  await page.goto(`${C}/captable`);
  await ready(page, 'Cap table');
  await expect(page.getByRole('grid').first()).toContainText('Priya Nair');

  await page.getByRole('radiogroup', { name: 'View' }).getByRole('radio', { name: 'By class' }).click();
  await expect(page).toHaveURL(/view=class/);
  await expect(page.getByRole('table', { name: /Cap table by share class/ })).toBeVisible();

  // `v` toggles back to by-stakeholder.
  await page.locator('body').press('v');
  await expect(page).not.toHaveURL(/view=class/);

  // As-of date input: URL carries the date and the header shows it.
  const asOf = page.getByLabel('As of', { exact: true });
  await asOf.fill('2025-06-30');
  await asOf.dispatchEvent('change');
  await expect(page).toHaveURL(/asOf=2025-06-30/);
  await expect(page.locator('main')).toContainText('30 Jun 2025');
});
