import { expect, test } from '@playwright/test';
import { expectNoSeriousA11y, signIn, useBigFleet } from './helpers';

const screens: [string, string, string][] = [
  ['Fleet', '/', 'grid'],
  ['Device', '/devices/7a2c9e14-5b3f-4d8a-a1e6-2f9b0c7d3e52', 'img'],
  ['Alerts', '/alerts', 'listbox'],
  ['Automation scripts', '/automation/scripts', 'tablist'],
  ['Automation runs', '/automation/runs', 'log'],
  ['Automation monitors', '/automation/monitors', 'table'],
  ['Patches catalogue', '/patches/catalogue', 'table'],
  ['Patches rollouts', '/patches/rollouts', 'progressbar']
];

for (const theme of ['dark', 'light'] as const) {
  test.describe(`axe (${theme})`, () => {
    test.use({ colorScheme: theme });

    test('sign-in has no serious/critical violations', async ({ page }) => {
      await page.goto('/signin');
      await expect(page.getByRole('heading', { name: 'Sign in to your fleet' })).toBeVisible();
      await expectNoSeriousA11y(page, 'Sign-in');
    });

    for (const [name, path, role] of screens) {
      test(`${name} has no serious/critical violations`, async ({ page, context, baseURL }) => {
        await signIn(context, baseURL!);
        if (name === 'Fleet') await useBigFleet(page);
        await page.goto(path);
        await expect(page.getByRole(role as 'grid').first()).toBeVisible();
        await page.waitForTimeout(300);
        await expectNoSeriousA11y(page, name);
      });
    }

    test('palette, run modal and drawer have no serious/critical violations', async ({ page, context, baseURL }) => {
      await signIn(context, baseURL!);
      await page.goto('/');
      const tile = page.getByRole('gridcell').first();
      await tile.click();
      await expect(page.getByRole('dialog', { name: /details/ })).toBeVisible();
      await expectNoSeriousA11y(page, 'Fleet drawer');
      await page.getByRole('button', { name: /^Run script/ }).click();
      await expect(page.getByRole('dialog', { name: /Run/ }).last()).toBeVisible();
      await expectNoSeriousA11y(page, 'Run modal');
      await page.keyboard.press('Escape');
      await page.keyboard.press('Control+k');
      await page.getByRole('combobox').fill('nw');
      await expect(page.getByRole('option').first()).toBeVisible();
      await expectNoSeriousA11y(page, 'Palette');
    });
  });
}
