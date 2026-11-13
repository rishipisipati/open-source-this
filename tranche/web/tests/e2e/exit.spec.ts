import { test, expect } from '@playwright/test';
import { C, signIn, ready } from './helpers';

test.beforeEach(async ({ context, baseURL }) => signIn(context, baseURL));

test('exit waterfall slider recomputes payouts and syncs the URL', async ({ page }) => {
  await page.goto(`${C}/exit?value=45000000`);
  await ready(page, 'Exit waterfall');
  const input = page.getByRole('textbox', { name: 'Exit value' });
  await expect(input).toHaveValue('45,000,000');
  await expect(page.getByRole('img', { name: /Payout by exit value/ })).toBeVisible();
  const table = page.getByRole('table', { name: /Payout by class at \$45,000,000/ });
  await expect(table).toBeVisible();

  // Keyboard on the slider: Shift+ArrowRight takes 10× steps; the input and table follow.
  const slider = page.getByRole('slider', { name: 'Exit value' });
  await slider.focus();
  await page.keyboard.press('Shift+ArrowRight');
  await expect(input).not.toHaveValue('45,000,000');
  await expect(slider).toHaveAttribute('aria-valuetext', /^Exit value \$/);
  await expect(page.getByRole('table', { name: /Payout by class at \$45,000,000/ })).toHaveCount(0);
  // Settled value lands in the URL (replaceState).
  await expect(page).not.toHaveURL(/value=45000000(&|$)/);

  // Expenses larger than the exit value: inline error that names the limit.
  const exp = page.getByRole('textbox', { name: 'Transaction expenses / debt' });
  await exp.fill('999b');
  await exp.blur();
  await expect(page.getByText(/Expenses can’t be larger than the exit value/)).toBeVisible();
  await exp.fill('0');
  await exp.blur();

  // Group by stakeholder → per-holder table with explainable payouts.
  await page.getByRole('radiogroup', { name: 'Group by' }).getByRole('radio', { name: 'Stakeholder' }).click();
  await expect(page).toHaveURL(/group=stakeholder/);
  const payout = page.getByRole('button', { name: /payout\. Press Enter to explain/ }).first();
  await payout.click();
  await expect(page.getByRole('complementary', { name: /Explain: .*payout at/ })).toBeVisible();

  // Breakpoint markers are explainable too.
  await page.getByRole('button', { name: /breakpoint 1\. Press Enter to explain/ }).click();
  await expect(page.getByRole('complementary', { name: /Explain: Breakpoint/ })).toBeVisible();
});
