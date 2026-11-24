import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession } from './helpers';

const routes: [string, string][] = [
  ['/inventory', 'Inventory'],
  ['/best-buy?product=1&site=12', 'Best Buy'],
  ['/dispatch', 'Dispatch Board'],
  ['/loads', 'Loads'],
  ['/setup', 'Simulator & Setup'],
];

for (const scheme of ['light', 'dark'] as const) {
  test(`every screen renders real content and passes axe (${scheme})`, async ({ page, context }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto('/sign-in');
    await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
    await expectNoSeriousA11y(page, `sign-in ${scheme}`);
    await withSession(context);
    for (const [path, heading] of routes) {
      await page.goto(path);
      await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
      // success state, not a skeleton: wait for the busy flag to clear
      await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
      await expectNoSeriousA11y(page, `${path} ${scheme}`);
    }
  });
}

// Prism examples hold one row per list; the rich fixture (route interception) exercises dense
// states: placed cards with check outlines, the drop popover, drawers.
import { installRichMocks } from '../fixtures/rich';

for (const scheme of ['light', 'dark'] as const) {
  test(`dense data screens pass axe (${scheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await installRichMocks(page);
    await page.goto('/dispatch');
    await expect(page.locator('[data-lane="T-01"] [data-load]').first()).toBeVisible();
    await page.locator('[data-load="1040"]').click();
    await expect(page.getByRole('dialog', { name: 'Why · L-1040' })).toContainText('Landed cost');
    await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
    await expectNoSeriousA11y(page, `dense dispatch ${scheme}`);
    await page.getByTestId('tray').locator('[data-load="1048"]').focus();
    await page.keyboard.press('Enter');
    for (let i = 0; i < 3; i++) await page.keyboard.press('ArrowDown');
    for (let i = 0; i < 4; i++) await page.keyboard.press('Shift+ArrowRight');
    await expect(page.getByTestId('eval-panel')).toContainText('L-1048 on T-04 at 10:00');
    await expect(page.getByTestId('eval-panel')).toContainText('Landed');
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('toast').first()).toContainText('L-1048 placed on T-04');
    await expectNoSeriousA11y(page, `dense dispatch popover ${scheme}`);
    for (const path of ['/inventory', '/best-buy?product=1&site=10', '/loads', '/setup?tab=prices', '/setup?tab=terminals']) {
      await page.goto(path);
      await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
      await expectNoSeriousA11y(page, `dense ${path} ${scheme}`);
    }
    await page.goto('/inventory');
    await page.locator('tbody tr[data-row]').first().click();
    await expect(page.getByText('Why this runout time').first()).toBeVisible();
    await expectNoSeriousA11y(page, `dense inventory drawer ${scheme}`);
  });
}
