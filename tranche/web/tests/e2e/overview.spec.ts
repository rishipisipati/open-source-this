import { test, expect } from '@playwright/test';
import { C, signIn, ready } from './helpers';

test.beforeEach(async ({ context, baseURL }) => signIn(context, baseURL));

test('overview shows KPIs, ownership and toggles basis', async ({ page }) => {
  await page.goto(C);
  await ready(page, 'Northwind Robotics');
  const fd = page.getByRole('region', { name: 'Fully diluted shares' });
  await expect(fd).toContainText('10,140,625');
  await expect(page.getByRole('region', { name: 'Last price per share' })).toContainText('$1.6000');
  await expect(page.getByRole('region', { name: 'Ownership, fully diluted' })).toBeVisible();

  // Basis toggle (Segmented radio) updates the URL and headings.
  await page.getByRole('radiogroup', { name: 'Basis' }).getByRole('radio', { name: 'Outstanding' }).click();
  await expect(page).toHaveURL(/basis=os/);
  await expect(page.getByRole('heading', { name: 'Ownership, outstanding' })).toBeVisible();

  // Keyboard: `f` toggles back.
  await page.locator('body').press('f');
  await expect(page).not.toHaveURL(/basis=os/);

  // A KPI number is explainable: Enter opens the Explain panel (server trace).
  await fd.getByRole('button', { name: /fully diluted shares\. Press Enter to explain/ }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('complementary', { name: /Explain/ })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('complementary', { name: /Explain/ })).toBeHidden();
});
