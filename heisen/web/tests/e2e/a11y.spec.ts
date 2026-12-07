import { test, expect, axe, setTheme } from './fixtures';

const screens: [string, string, RegExp | string][] = [
  ['overview', '/', 'Overview'],
  ['tests', '/tests', 'Tests'],
  ['test detail', '/tests/88', 'applies coupon after cart refresh'],
  ['runs', '/runs', 'Runs'],
  ['quarantine', '/quarantine', 'Quarantine'],
];

for (const theme of ['dark', 'light'] as const) {
  test.describe(`axe ${theme}`, () => {
    for (const [name, path, h1] of screens) {
      test(`${name} has no serious/critical violations`, async ({ authed: page }) => {
        await setTheme(page, theme);
        await page.goto(path);
        await expect(page.getByRole('heading', { level: 1, name: h1 })).toBeVisible();
        await page.waitForTimeout(400);
        await axe(page, `${name}/${theme}`);
      });
    }
    test('sign-in has no serious/critical violations', async ({ page }) => {
      await setTheme(page, theme);
      await page.goto('/sign-in');
      await expect(page.getByLabel('Email')).toBeVisible();
      await axe(page, `sign-in/${theme}`);
    });
    test('run drawer and runs empty state', async ({ authed: page }) => {
      await setTheme(page, theme);
      await page.goto('/runs');
      await page.getByRole('row', { name: /Run 9d03e7b/ }).click();
      await expect(page.getByRole('dialog')).toContainText('Attempt 1');
      await axe(page, `run drawer/${theme}`);
      await page.keyboard.press('Escape');
      await page.route('**/api/v1/projects/*/runs?*', (r) =>
        r.fulfill({ json: { total: 0, next_offset: null, items: [] } }),
      );
      await page.reload();
      await expect(page.getByText('No runs yet.')).toBeVisible();
      await axe(page, `runs empty/${theme}`);
    });
  });
}
