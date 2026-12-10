import { test, expect } from '@playwright/test';
import { asTeacher, expectNoSeriousA11y, withSession } from './helpers';

// One entry per screen: [path, level-1 heading, role].
const SCREENS: [string, string | RegExp, 'student' | 'teacher'][] = [
  ['/workspaces', 'Workspaces', 'student'],
  ['/solver?w=3', 'Distributive property', 'student'],
  ['/does-not-exist', 'Page not found', 'student'],
  ['/class', 'Class live', 'teacher'],
  ['/skills', 'Skills report', 'teacher'],
  ['/templates', 'Problem templates', 'teacher'],
];

for (const scheme of ['light', 'dark'] as const) {
  test(`every screen renders and passes axe (${scheme})`, async ({ page, context }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto('/sign-in');
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
    await expectNoSeriousA11y(page, `sign-in ${scheme}`);
    await withSession(context);
    for (const [path, heading, role] of SCREENS) {
      if (role === 'teacher') await asTeacher(page);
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
  await page.goto('/workspaces');
  await page.getByRole('button', { name: 'Dark theme' }).click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await expect(page.getByRole('button', { name: 'Dark theme' })).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: 'System theme' }).click();
  await expect(page.locator('html')).not.toHaveAttribute('data-theme', /.+/);
});
