import { expect, test } from '@playwright/test';
import { signIn, useBigFleet } from '../e2e/helpers';

/** Screenshot critique of the Fleet screen vs handoff/design/mockup-fleet-*.png (1440x900 @1x). */
for (const theme of ['dark', 'light'] as const) {
  test(`fleet ${theme}`, async ({ page, context, baseURL }) => {
    await page.emulateMedia({ colorScheme: theme });
    await signIn(context, baseURL!);
    await useBigFleet(page);
    await page.goto('/');
    await expect(page.getByRole('grid')).toBeVisible();
    await page.waitForTimeout(600);
    const hd = page.getByRole('gridcell').nth(17);
    await hd.hover();
    await page.waitForTimeout(500);
    await page.screenshot({ path: `test-results/fleet-${theme}.png` });
  });
}
