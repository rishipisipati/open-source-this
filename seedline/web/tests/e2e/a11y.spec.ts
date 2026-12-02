import { test, expect, addSession, setTheme, seriousViolations } from './fixtures';

const screens = [
  { route: 'overview', ready: { role: 'heading' as const, name: 'Funnel by stage' } },
  { route: 'requests', ready: { role: 'row' as const, name: /@glowwithmaya/ } },
  { route: 'rules', ready: { role: 'table' as const, name: /Live versus draft/ } },
  { route: 'creators', ready: { role: 'row' as const, name: /@glowwithmaya/ } },
  { route: 'outreach', ready: { role: 'heading' as const, name: 'Outbox' } },
];

for (const theme of ['light', 'dark'] as const) {
  test.describe(`axe ${theme}`, () => {
    test(`sign-in has no serious violations (${theme})`, async ({ page }) => {
      await setTheme(page, theme);
      await page.goto('/#/sign-in');
      await expect(page.getByRole('form', { name: 'Sign in' })).toBeVisible();
      await expect(page.locator('html')).toHaveAttribute('data-theme', theme);
      expect(await seriousViolations(page)).toEqual([]);
    });

    for (const s of screens) {
      test(`${s.route} has no serious violations (${theme})`, async ({ page }) => {
        await setTheme(page, theme);
        await addSession(page);
        await page.goto(`/#/${s.route}`);
        await expect(page.getByRole(s.ready.role, { name: s.ready.name }).first()).toBeVisible();
        await page.waitForTimeout(300);
        expect(await seriousViolations(page)).toEqual([]);
      });
    }

    test(`creator drawer has no serious violations (${theme})`, async ({ page }) => {
      await setTheme(page, theme);
      await addSession(page);
      await page.goto('/#/creators');
      await page.getByRole('row', { name: /@glowwithmaya/ }).click();
      await expect(page.getByRole('heading', { name: 'ROI breakdown' })).toBeVisible();
      expect(await seriousViolations(page)).toEqual([]);
    });
  });
}
