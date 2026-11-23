import { test, expect } from '@playwright/test';
import { signedIn } from './helpers';

test('browses Files and opens the drawer from the keyboard', async ({ page }) => {
  await signedIn(page);
  await expect(page.getByRole('tree', { name: 'Folders' }).getByRole('treeitem', { name: /Fernhill bucket/ })).toBeVisible();
  const grid = page.getByRole('grid', { name: /Files in/ });
  const row = grid.getByRole('row', { name: /vendor-list\.csv/ });
  await expect(row).toBeVisible();
  await expect(row).toContainText('Confidential');
  await row.focus();
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: 'q3-close.csv' });
  await expect(drawer).toBeVisible();
  await expect(drawer.getByText('# Onboarding checklist')).toBeVisible();
  await drawer.getByRole('tab', { name: /Access/ }).click();
  await expect(drawer.getByText('Maya Okafor')).toBeVisible();
  await expect(drawer.getByText('Blocked', { exact: true })).toBeVisible();
  await expect(drawer.getByText(/Confidential blocks external guests/)).toBeVisible();
  await drawer.getByRole('tab', { name: /Label/ }).click();
  await expect(drawer.getByRole('radio', { name: /Inherit/ })).toBeChecked();
  await page.keyboard.press('Escape');
  await expect(drawer).toBeHidden();
  await expect(row).toBeFocused();
});

test('Share modal shows the live blast-radius preview and grants', async ({ page }) => {
  await signedIn(page);
  await page.getByRole('row', { name: /vendor-list\.csv/ }).click();
  const drawer = page.getByRole('dialog', { name: 'q3-close.csv' });
  await drawer.getByRole('button', { name: /Share/ }).click();
  const modal = page.getByRole('dialog', { name: /Share q3-close\.csv/ });
  await expect(modal).toBeVisible();
  const picker = modal.getByRole('combobox', { name: 'Share with' });
  await picker.fill('Con');
  await page.getByRole('option', { name: /Contractors/ }).click();
  await expect(modal.getByTestId('impact-total')).toHaveText('+412 files');
  await expect(modal.getByText('3 Confidential blocked by rule')).toBeVisible();
  await expect(modal.getByText(/7 people \(2 guests\)/)).toBeVisible();
  await modal.getByRole('button', { name: 'Grant Viewer' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Granted Viewer on Finance to Contractors' })).toBeVisible();
  await expect(modal).toBeHidden();
});

test('new folder modal creates a folder', async ({ page }) => {
  await signedIn(page);
  await page.getByRole('grid').waitFor();
  await page.keyboard.press('n');
  const modal = page.getByRole('dialog', { name: 'New folder' });
  await modal.getByLabel('Name').fill('Q4 close');
  await modal.getByRole('button', { name: 'Create folder' }).click();
  await expect(page.getByText('Created folder Q4 close')).toBeVisible();
});
