import { test, expect } from '@playwright/test';
import { C, signIn, ready } from './helpers';

test.beforeEach(async ({ context, baseURL }) => signIn(context, baseURL));

test('⌘K palette navigates and runs commands from the keyboard', async ({ page }) => {
  await page.goto(C);
  await ready(page, 'Northwind Robotics');
  await page.keyboard.press('Control+k');
  const dialog = page.getByRole('dialog', { name: 'Command palette' });
  await expect(dialog).toBeVisible();
  const box = dialog.getByRole('combobox');
  await expect(box).toBeFocused();
  await box.fill('exit waterfall');
  await expect(dialog.getByRole('option').first()).toContainText(/Exit waterfall/);
  await page.keyboard.press('Enter');
  await expect(dialog).toBeHidden();
  await expect(page).toHaveURL(new RegExp(`${C}/exit`));
  await ready(page, 'Exit waterfall');

  // Esc closes; `g c` sequence navigates without the palette.
  await page.keyboard.press('Control+k');
  await expect(dialog).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await page.locator('body').press('g');
  await page.locator('body').press('c');
  await expect(page).toHaveURL(new RegExp(`${C}/captable`));

  // `?` opens the shortcut sheet.
  await page.locator('body').press('?');
  await expect(page.getByRole('dialog', { name: /Keyboard shortcuts/ })).toBeVisible();
});
