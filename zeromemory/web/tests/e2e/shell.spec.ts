import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession } from './helpers';

// Shell behaviour: g-key navigation, the shortcuts modal (focus trap), theme cycling, mode chip.
test.beforeEach(async ({ page, context }) => {
  await withSession(context);
  await page.goto('/vow');
  await expect(page.getByRole('heading', { level: 1, name: 'The Vow' })).toBeVisible();
});

test('g then a key navigates; the nav marks the current page', async ({ page }) => {
  for (const [key, h1, path] of [
    ['p', 'Personas', '/personas'],
    ['v', 'Voices', '/voices'],
    ['e', 'Engines', '/engines'],
    ['w', 'The Vow', '/vow'],
  ] as const) {
    await page.keyboard.press('g');
    await page.keyboard.press(key);
    await expect(page).toHaveURL(new RegExp(`${path}$`));
    await expect(page.getByRole('heading', { level: 1, name: h1 })).toBeVisible();
    await expect(page.getByRole('link', { name: h1 })).toHaveAttribute('aria-current', 'page');
  }
  // On Engines, "g p" must navigate, not run the probe.
  await page.goto('/engines');
  await expect(page.getByRole('heading', { level: 1, name: 'Engines' })).toBeVisible();
  const probes: string[] = [];
  page.on('request', (r) => r.url().includes('/api/engines/probe') && probes.push(r.url()));
  await page.keyboard.press('g');
  await page.keyboard.press('p');
  await expect(page).toHaveURL(/\/personas$/);
  expect(probes).toEqual([]);
  await expect(page.getByTestId('mode-chip')).toBeVisible();
});

test('? opens the shortcuts list; focus is trapped; Escape returns focus', async ({ page }) => {
  await page.getByRole('button', { name: /Refresh/ }).focus();
  await page.keyboard.press('?');
  const dlg = page.getByRole('dialog', { name: 'Keyboard shortcuts' });
  await expect(dlg).toBeVisible();
  await expect(dlg).toHaveAttribute('aria-modal', 'true');
  await expect(dlg).toContainText('Hold to talk');
  await expectNoSeriousA11y(page, 'shortcuts modal');
  await page.keyboard.press('Tab');
  await expect(dlg.getByRole('button', { name: 'Close' })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(dlg.getByRole('button', { name: 'Close' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();
  await expect(page.getByRole('button', { name: /Refresh/ })).toBeFocused();
});

test('t cycles the theme, and shortcuts are ignored while typing', async ({ page }) => {
  await page.keyboard.press('t');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  await page.goto('/personas');
  await expect(page.getByRole('button', { name: /New vessel/ }).first()).toBeVisible(); // hydrated: shortcuts are bound
  await page.keyboard.press('n');
  const name = page.getByRole('dialog', { name: 'New vessel' }).getByLabel('Name');
  await name.fill('gp');
  await expect(page).toHaveURL(/\/personas$/);
  await expect(name).toHaveValue('gp');
});
