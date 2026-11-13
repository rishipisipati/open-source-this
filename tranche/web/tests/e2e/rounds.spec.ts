import { test, expect } from '@playwright/test';
import { C, SCENARIO, signIn, ready } from './helpers';

test.beforeEach(async ({ context, baseURL }) => signIn(context, baseURL));

test('round modeler recomputes live, explains PPS and saves', async ({ page }) => {
  await page.goto(`${C}/rounds/${SCENARIO}`);
  await ready(page, /^Round scenario: /);
  const name = page.getByLabel('Scenario name');
  await expect(name).toHaveValue('Series A — lead $6M');

  const ppsKpi = page.getByRole('region', { name: 'Price per share' });
  const pps = ppsKpi.getByRole('button', { name: /price per share\. Press Enter to explain/ });
  await expect(pps).toBeVisible();
  const before = await pps.textContent();

  // Live edit: typing a new pre-money recomputes PPS without saving.
  const pre = page.getByRole('textbox', { name: 'Pre-money valuation' });
  await pre.fill('30m');
  await pre.blur();
  await expect(pps).not.toHaveText(before ?? '');
  await expect(page.getByRole('status').filter({ hasText: 'Unsaved changes' })).toBeVisible();

  // Slider keyboard: arrow keys move the valuation and announce via aria-valuetext.
  const slider = page.getByRole('slider', { name: 'Pre-money valuation' });
  await slider.focus();
  const vt = await slider.getAttribute('aria-valuetext');
  await page.keyboard.press('ArrowRight');
  await expect(slider).not.toHaveAttribute('aria-valuetext', vt ?? '');

  // Explain: the panel shows the derivation with numbered steps and traces the inputs.
  await pps.click();
  const panel = page.getByRole('complementary', { name: /Explain: Price per share/ });
  await expect(panel).toBeVisible();
  await expect(panel.getByRole('heading', { level: 2 })).toBeFocused();
  await expect(panel.locator('ol li').first()).toBeVisible();
  await expect(panel).toContainText('PPS = pre-money ÷ pre-money FD shares');
  // The panel tracks live edits.
  const shown = await panel.locator('.num').first().textContent();
  await pre.fill('40m');
  await pre.blur();
  await expect(panel.locator('.num').first()).not.toHaveText(shown ?? '');

  // Invalid input: results dim with a status message, field error says what to fix.
  await pre.fill('');
  await pre.blur();
  await expect(page.getByText('Fix the highlighted inputs to update results.')).toBeVisible();
  await pre.fill('24m');
  await pre.blur();
  await expect(page.getByText('Fix the highlighted inputs to update results.')).toBeHidden();

  // Save (⌘/Ctrl+S) — Prism validates the PUT body against the contract.
  await page.keyboard.press('Control+s');
  await expect(page.getByRole('status').filter({ hasText: /^Saved / }).first()).toBeVisible();
});

test('scenario list → compare two scenarios', async ({ page }) => {
  await page.goto(`${C}/rounds/compare?ids=${SCENARIO}`);
  await expect(page.getByText('Pick at least two scenarios to compare.')).toBeVisible();
  await page.goto(`${C}/rounds/compare?ids=${SCENARIO},${SCENARIO.replace(/1$/, '2')}`);
  await expect(page.getByRole('grid', { name: 'Scenario comparison' })).toContainText('Price per share');
  await expect(page.getByRole('grid', { name: 'Scenario comparison' })).toContainText('Baseline');
});
