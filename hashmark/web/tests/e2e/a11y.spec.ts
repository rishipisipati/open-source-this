import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession } from './helpers';
import { mockRich } from './fixtures';

// FRONTEND: add one entry per screen: [path, level-1 heading].
const SCREENS: [string, string][] = [
  ['/', 'Sessions'],
  ['/sessions/1/code', 'Spring Cup v Harbor FC'],
  ['/sessions/1/analyze', 'Analyze Spring Cup v Harbor FC'],
  ['/playlists', 'Playlists'],
  ['/playlists/1', 'Right-side shots'],
  ['/code-windows', 'Code windows'],
  ['/does-not-exist', 'Page not found'],
];

for (const scheme of ['light', 'dark'] as const) {
  test(`every screen renders and passes axe (${scheme})`, async ({ page, context }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto('/sign-in');
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
    await expectNoSeriousA11y(page, `sign-in ${scheme}`);
    await withSession(context);
    await mockRich(page);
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
  await page.goto('/');
  await page.getByRole('button', { name: 'Dark theme' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await expect(page.getByRole('button', { name: 'Dark theme' })).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: 'System theme' }).click();
  await expect(page.locator('html')).not.toHaveAttribute('data-theme', /.+/);
});
