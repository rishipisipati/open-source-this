import { test, expect } from '@playwright/test';
import { expectNoOverflow, signIn } from './helpers';

test.use({ viewport: { width: 390, height: 844 } });

for (const route of ['live', 'matches', 'matches/30', 'trends', 'setup']) {
  test(`390 px: ${route} has no page overflow and a menu button`, async ({ page, context }) => {
    await signIn(context);
    await page.goto(`/#/${route}`);
    await expect(page.locator('h1').first()).toBeVisible();
    await page.waitForTimeout(300);
    await expectNoOverflow(page);
    await page.getByRole('button', { name: 'Open menu' }).click();
    await expect(page.getByRole('dialog', { name: 'Menu' }).getByRole('navigation', { name: 'Main' })).toBeVisible();
  });
}

test('390 px: sign-in has no overflow', async ({ page }) => {
  await page.goto('/#/signin');
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await expectNoOverflow(page);
});
