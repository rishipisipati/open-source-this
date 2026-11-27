import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession } from './helpers';
import { richCanvas } from './fixtures';

// FRONTEND: add one entry per screen: [path, level-1 heading].
const SCREENS: [string, string][] = [
  ['/journeys', 'Journeys'],
  ['/journeys/1', 'Cart abandonment'],
  ['/segments', 'Segments'],
  ['/messages', 'Messages'],
  ['/profiles', 'Profiles'],
  ['/profiles/1', 'Ada Lovelace'],
  ['/does-not-exist', 'Page not found'],
];

for (const scheme of ['light', 'dark'] as const) {
  test(`every screen renders and passes axe (${scheme})`, async ({ page, context }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto('/sign-in');
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
    await expectNoSeriousA11y(page, `sign-in ${scheme}`);
    await withSession(context);
    for (const [path, heading] of SCREENS) {
      await page.goto(path);
      await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
      // success state, not a skeleton: wait for every busy region to clear
      await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
      await expectNoSeriousA11y(page, `${path} ${scheme}`);
    }
  });
}

test('theme toggle forces dark and persists across reloads', async ({ page, context }) => {
  await withSession(context);
  await page.goto('/journeys');
  await page.getByRole('button', { name: 'Dark theme' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await expect(page.getByRole('button', { name: 'Dark theme' })).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: 'System theme' }).click();
  await expect(page.locator('html')).not.toHaveAttribute('data-theme', /.+/);
});

for (const scheme of ['light', 'dark'] as const) {
  test(`rich canvas, list view, drawer and trace pass axe (${scheme})`, async ({ page, context }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await withSession(context);
    await richCanvas(page);
    await page.goto('/journeys/1');
    await expect(page.getByTestId('edge-pill').first()).toBeVisible();
    await expectNoSeriousA11y(page, `canvas ${scheme}`);
    await page.locator('[data-node="split"]').dblclick();
    await expect(page.getByRole('dialog', { name: 'plan = pro ?' })).toBeVisible();
    await expectNoSeriousA11y(page, `node drawer ${scheme}`);
    await page.keyboard.press('Escape');
    await page.getByRole('radio', { name: 'List' }).click();
    await expect(page.getByRole('table')).toBeVisible();
    await expectNoSeriousA11y(page, `list view ${scheme}`);
  });
}
