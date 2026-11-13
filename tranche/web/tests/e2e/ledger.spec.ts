import { test, expect } from '@playwright/test';
import { C, signIn, ready } from './helpers';

test.beforeEach(async ({ context, baseURL }) => signIn(context, baseURL));

test('add-transaction drawer validates, then records a grant', async ({ page }) => {
  await page.goto(`${C}/ledger`);
  await ready(page, 'Ledger');

  // Open the type picker with `n`, pick "Grant options" with accelerator 2.
  await page.locator('body').press('n');
  await expect(page.getByRole('option', { name: /Grant options/ })).toBeVisible();
  await page.getByRole('option', { name: /Grant options/ }).click();
  const drawer = page.getByRole('dialog', { name: 'Grant options' });
  await expect(drawer).toBeVisible();
  await expect(page).toHaveURL(/ledger\/new\?type=grant_options/);

  // Submit empty: summary + field errors + focus on the first invalid field.
  await drawer.getByRole('button', { name: /^Grant options/ }).click();
  const summary = drawer.getByRole('alert').filter({ hasText: /Fix \d+ fields? to continue/ });
  await expect(summary).toBeVisible();
  await expect(drawer.getByLabel(/^Quantity/)).toHaveAttribute('aria-invalid', 'true');
  await expect(drawer.locator('[aria-invalid="true"]').first()).toBeFocused();

  // Bad number input says what to fix.
  await drawer.getByLabel(/^Quantity/).fill('12.5');
  await drawer.getByLabel(/^Quantity/).blur();
  await expect(drawer.locator('#tx-quantity-error')).toHaveText('Enter a whole number of options, like 25,000.');
  await expect(drawer.getByRole('link', { name: 'Enter a whole number of options, like 25,000.' })).toHaveAttribute('href', '#tx-quantity');

  // Fill valid values.
  const who = drawer.getByRole('combobox', { name: /^Stakeholder/ });
  await who.click();
  await who.pressSequentially('Maya', { delay: 20 });
  await expect(who).toHaveAttribute('aria-expanded', 'true');
  await page.keyboard.press('Enter');
  await expect(who).toHaveValue('Maya Okafor');
  await drawer.getByLabel(/^Quantity/).fill('10k');
  await drawer.getByLabel(/^Strike price/).fill('0.42');
  await drawer.getByLabel(/^Strike price/).blur();
  await expect(drawer.getByLabel(/^Quantity/)).toHaveValue('10,000');

  // ⌘/Ctrl+Enter submits.
  await drawer.getByLabel(/^Strike price/).press('Control+Enter');
  await expect(page.getByRole('status').filter({ hasText: /Grant options recorded as #\d+\./ })).toBeVisible();
  await expect(drawer).toBeHidden();
});

test('Esc on a dirty drawer asks to discard', async ({ page }) => {
  await page.goto(`${C}/ledger/new?type=issue_safe`);
  const drawer = page.getByRole('dialog', { name: 'Issue SAFE' });
  await expect(drawer).toBeVisible();
  await drawer.getByLabel(/^Principal/).fill('250000');
  await page.keyboard.press('Escape');
  await expect(page.getByRole('alertdialog', { name: 'Discard changes?' })).toBeVisible();
  await page.getByRole('button', { name: 'Discard' }).click();
  await expect(drawer).toBeHidden();
});
