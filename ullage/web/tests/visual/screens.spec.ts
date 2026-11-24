import { test } from '@playwright/test';
import { installRichMocks } from '../fixtures/rich';

const OUT = process.env.SHOT_DIR ?? 'test-results/screens';
const themes = (process.env.SHOT_THEMES ?? 'light').split(',');

for (const theme of themes) {
  test(`screens ${theme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: theme as 'light' | 'dark', reducedMotion: 'reduce' });
    await installRichMocks(page);
    for (const [name, path] of [
      ['inventory', '/inventory'],
      ['best-buy', '/best-buy?site=10'],
      ['dispatch', '/dispatch'],
      ['loads', '/loads'],
      ['setup', '/setup?tab=prices'],
    ] as const) {
      await page.goto(path);
      await page.waitForTimeout(600);
      await page.screenshot({ path: `${OUT}/${theme}-${name}.png` });
    }
    // dispatch: select a placed card (why panel) and drag a tray card mid-flight
    await page.goto('/dispatch');
    await page.locator('[data-load="1040"]').click();
    await page.waitForTimeout(500);
    const card = page.locator('[data-testid="tray"] [data-load="1048"]');
    const track = page.locator('[data-testid="track-T-04"]');
    const cb = (await card.boundingBox())!;
    const tb = (await track.boundingBox())!;
    await page.mouse.move(cb.x + 20, cb.y + 20);
    await page.mouse.down();
    await page.mouse.move(cb.x + 60, cb.y + 30, { steps: 4 });
    await page.mouse.move(tb.x + 300, tb.y + 40, { steps: 8 });
    await page.waitForTimeout(700);
    await page.screenshot({ path: `${OUT}/${theme}-dispatch-drag.png` });
    await page.mouse.up();
    await page.waitForTimeout(700);
    await page.screenshot({ path: `${OUT}/${theme}-dispatch-dropped.png` });
    await page.goto('/inventory');
    await page.locator('tbody tr[data-row]').first().click();
    await page.waitForTimeout(500);
    await page.screenshot({ path: `${OUT}/${theme}-inventory-drawer.png` });
    await page.context().clearCookies();
  });
}
