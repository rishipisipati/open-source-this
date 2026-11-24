import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession } from './helpers';

// Keyboard + ARIA behaviour of the shared components, exercised on the Home gallery.
// When FRONTEND replaces Home, move these checks onto a real screen that uses the components.
test.beforeEach(async ({ page, context }) => {
  await withSession(context);
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: 'Home' })).toBeVisible();
});

test('table sorts by header and opens a drawer from the keyboard', async ({ page }) => {
  const nameHeader = page.getByRole('columnheader', { name: 'Name' });
  await expect(nameHeader).toHaveAttribute('aria-sort', 'ascending');
  await expect(page.locator('tbody tr[data-row]').first()).toContainText('Alpha');
  await nameHeader.getByRole('button').click();
  await expect(nameHeader).toHaveAttribute('aria-sort', 'descending');
  await expect(page.locator('tbody tr[data-row]').first()).toContainText('Charlie');
  await page.getByRole('columnheader', { name: 'Count' }).getByRole('button').click();
  await expect(page.locator('tbody tr[data-row]').first()).toContainText('Bravo');

  const first = page.locator('tbody tr[data-row]').first();
  await first.focus();
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('tbody tr[data-row]').nth(1)).toBeFocused();
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: 'Alpha' });
  await expect(drawer).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Alpha' })).toBeFocused();
  await expectNoSeriousA11y(page, 'drawer');
  await page.keyboard.press('Escape');
  await expect(drawer).toBeHidden();
  await expect(page.locator('tbody tr[data-row]').nth(1)).toBeFocused();
});

test('tabs move with arrow keys', async ({ page }) => {
  const table = page.getByRole('tab', { name: /Table/ });
  await table.focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tab', { name: 'Form' })).toBeFocused();
  await expect(page.getByRole('tab', { name: 'Form' })).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('tabpanel', { name: 'Form' })).toBeVisible();
  await page.keyboard.press('End');
  await expect(page.getByRole('tab', { name: 'States' })).toBeFocused();
  await expect(page.getByRole('tabpanel', { name: 'States' }).getByRole('alert')).toContainText("Couldn't load");
  await page.keyboard.press('Home');
  await expect(table).toHaveAttribute('aria-selected', 'true');
});

test('confirm dialog traps focus, cancels on Escape and confirms with a toast', async ({ page }) => {
  await page.getByRole('tab', { name: 'Form' }).click();
  const del = page.getByRole('button', { name: 'Delete' });
  await del.click();
  const dlg = page.getByRole('dialog', { name: 'Delete sample?' });
  await expect(dlg).toBeVisible();
  await expect(dlg).toHaveAttribute('aria-modal', 'true');
  await expectNoSeriousA11y(page, 'confirm dialog');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(dlg.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();
  await expect(del).toBeFocused();
  await del.click();
  await dlg.getByRole('button', { name: 'Delete' }).click();
  await expect(page.getByTestId('toast').first()).toContainText('Deleted');
  await page.getByRole('button', { name: 'Fail' }).click();
  await expect(page.getByRole('alert').filter({ hasText: 'Something failed' })).toBeVisible();
});
