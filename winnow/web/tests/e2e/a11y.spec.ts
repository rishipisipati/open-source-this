import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession } from './helpers';

// FRONTEND: add one entry per screen: [path, level-1 heading].
const SCREENS: [string, string][] = [
  ['/search', 'Search'],
  ['/search?q=penalty', 'Search'],
  ['/review?batch=7', 'Review'],
  ['/privilege', 'Privilege'],
  ['/productions', 'Productions'],
  ['/matter', 'Matter'],
  ['/matter?tab=model', 'Matter'],
  ['/matter?tab=validation', 'Matter'],
  ['/matter?tab=audit', 'Matter'],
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
  await page.goto('/matter');
  await page.getByRole('button', { name: 'Dark theme' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await expect(page.getByRole('button', { name: 'Dark theme' })).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: 'System theme' }).click();
  await expect(page.locator('html')).not.toHaveAttribute('data-theme', /.+/);
});
