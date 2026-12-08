import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, signIn } from './helpers';

// The default run scans dark; this pass scans every screen in the light theme.
test.use({ colorScheme: 'light' });

const screens: [string, RegExp][] = [
  ['live', /Shadow Fiend, Radiant side/],
  ['matches', /^Matches$/],
  ['matches/30', /^Shadow Fiend$/],
  ['trends', /^Trends$/],
  ['setup', /^Setup$/],
];

for (const [route, heading] of screens) {
  test(`light theme axe: ${route}`, async ({ page, context }) => {
    await signIn(context);
    await page.goto(`/#/${route}`);
    await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
    await expect(page.locator('.progress-line')).toHaveCount(0);
    await expectNoSeriousA11y(page);
  });
}

test('light theme axe: sign-in', async ({ page }) => {
  await page.goto('/#/signin');
  await expect(page.getByText('Demo install:')).toBeVisible();
  await expectNoSeriousA11y(page);
});
