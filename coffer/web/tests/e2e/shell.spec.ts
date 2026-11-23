import { test, expect } from '@playwright/test';
import { signedIn } from './helpers';

test('g-chords navigate, ? opens the shortcut sheet, theme toggles', async ({ page }) => {
  await signedIn(page);
  await page.getByRole('grid').waitFor();
  await page.keyboard.press('g');
  await page.keyboard.press('r');
  await expect(page.getByRole('heading', { level: 1, name: 'Reach' })).toBeVisible();
  await page.keyboard.press('g');
  await page.keyboard.press('p');
  await expect(page.getByRole('heading', { level: 1, name: 'Policy' })).toBeVisible();
  await page.keyboard.press('?');
  await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeHidden();
  await page.getByRole('button', { name: /Switch theme/ }).click();
  await expect(page.locator('html')).toHaveClass(/light/);
});

test('global search finds files and opens them in Files', async ({ page }) => {
  await signedIn(page, '#/reach');
  await page.keyboard.press('/');
  const box = page.getByRole('combobox', { name: 'Search files and text' });
  await expect(box).toBeFocused();
  await box.fill('onboarding');
  const opt = page.getByRole('option', { name: /onboarding-checklist\.md/ });
  await expect(opt).toBeVisible();
  await box.press('Enter');
  await expect(page.getByRole('heading', { level: 1, name: 'Files' })).toBeVisible();
  await expect(page.getByRole('dialog', { name: 'q3-close.csv' })).toBeVisible();
});

test('view as: read-only banner, writes disabled, Esc exits', async ({ page }) => {
  const viewAsReq = page.waitForRequest((r) => r.url().includes('/api/items/') && r.method() === 'GET');
  await signedIn(page, '#/files?as=5d1e9c40-7a2b-4c3d-9e8f-1a2b3c4d5e02');
  const chip = page.getByRole('status').filter({ hasText: 'Viewing as Maya Okafor' });
  await expect(chip).toContainText('guest · group Contractors');
  const upload = page.getByRole('button', { name: /Upload/ }).first();
  await expect(upload).toHaveAttribute('aria-disabled', 'true');
  await expect(upload).toHaveAttribute('title', 'Read-only while viewing as someone else');
  const req = await viewAsReq;
  expect(req.headers()['x-view-as']).toBe('5d1e9c40-7a2b-4c3d-9e8f-1a2b3c4d5e02');
  await page.locator('body').click({ position: { x: 700, y: 600 } });
  await page.keyboard.press('Escape');
  await expect(page.getByRole('status').filter({ hasText: 'Viewing as you (Admin)' })).toBeVisible();
});
