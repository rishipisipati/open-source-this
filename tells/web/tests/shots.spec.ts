// Screenshot helper (not an assertion suite): TELLS_SHOTS=/some/dir npx playwright test tests/shots.spec.ts
// Captures every screen from the sample data at 1440 x 900 (scale 1), light and dark, plus 380 px home.
import { test } from '@playwright/test';
import { SCREEN_NAMES, closePrompts, loadSample, nav } from './helpers';

const dir = process.env.TELLS_SHOTS;
test.skip(!dir, 'set TELLS_SHOTS to a folder to capture screenshots');

for (const scheme of ['light', 'dark'] as const) {
  test(`screens ${scheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
    await loadSample(page);
    await page.screenshot({ path: `${dir}/${scheme}-who-is-you.png` });
    await closePrompts(page);
    for (const s of SCREEN_NAMES) {
      await nav(page, s);
      await page.screenshot({ path: `${dir}/${scheme}-${s.replace(/\W+/g, '-').toLowerCase()}.png`, fullPage: s !== 'Your tells' });
    }
  });
}

test('380 px', async ({ page }) => {
  await page.setViewportSize({ width: 380, height: 800 });
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/');
  await page.screenshot({ path: `${dir}/380-start.png`, fullPage: true });
  await loadSample(page);
  await closePrompts(page);
  await page.screenshot({ path: `${dir}/380-tells.png`, fullPage: true });
  for (const s of ['Rhythm', 'People', 'According to Meta']) {
    await nav(page, s);
    await page.screenshot({ path: `${dir}/380-${s.replace(/\W+/g, '-').toLowerCase()}.png`, fullPage: true });
  }
});
