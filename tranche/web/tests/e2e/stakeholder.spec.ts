import { test, expect } from '@playwright/test';
import { C, PRIYA, signIn, ready } from './helpers';

test.beforeEach(async ({ context, baseURL }) => signIn(context, baseURL));

test('stakeholder list → detail with vesting, holdings and activity', async ({ page }) => {
  await page.goto(`${C}/stakeholders`);
  await ready(page, 'Stakeholders');
  // Grid keyboard: focus the first row and open it with Enter.
  const firstRow = page.getByRole('grid').locator('tbody tr[data-row]').first();
  await firstRow.focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(new RegExp(`${C}/stakeholders/[0-9a-f-]+`));

  await page.goto(`${C}/stakeholders/${PRIYA}`);
  await ready(page, 'Priya Nair');
  await expect(page.getByRole('heading', { name: 'Vesting' })).toBeVisible();
  await expect(page.getByRole('img', { name: /Vesting for grant/ })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Holdings' })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Activity' })).toBeVisible();
  await page.getByRole('button', { name: 'Show data table' }).click();
  await expect(page.getByRole('table', { name: /vesting/i }).or(page.locator('table caption', { hasText: /vesting/i })).first()).toBeVisible();
});
