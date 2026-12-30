// axe-core on every screen (no serious or critical issues), at 1440 and 380 px, light and dark.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import { SCREEN_NAMES, closePrompts, loadSample, nav } from './helpers';

async function axe(page: Page, where: string) {
  const r = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']).analyze();
  const bad = r.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  const summary = bad.map((v) => `${v.id} (${v.impact}): ${v.nodes.slice(0, 3).map((n) => n.target.join(' ')).join(' | ')}`);
  expect(summary, `axe on ${where}`).toEqual([]);
}

test('start screen', async ({ page }) => {
  await page.goto('/');
  await axe(page, 'start');
});

test('every screen at 1440 px', async ({ page }) => {
  await loadSample(page);
  await expect(page.getByRole('dialog', { name: 'Which one is you?' })).toBeVisible();
  await axe(page, 'which one is you');
  await closePrompts(page);
  for (const s of SCREEN_NAMES) {
    await nav(page, s);
    await axe(page, s);
  }
  await nav(page, 'People');
  await page.locator('button[data-person]').first().click();
  await axe(page, 'person drawer');
});

test('home and People at 380 px', async ({ page }) => {
  await page.setViewportSize({ width: 380, height: 800 });
  await loadSample(page);
  await closePrompts(page);
  await axe(page, 'tells 380');
  await nav(page, 'People');
  await axe(page, 'people 380');
});

test('dark mode', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'dark' });
  await loadSample(page);
  await closePrompts(page);
  for (const s of ['Your tells', 'Rhythm', 'Where you talk', 'According to Meta']) {
    await nav(page, s);
    await axe(page, `${s} dark`);
  }
});
