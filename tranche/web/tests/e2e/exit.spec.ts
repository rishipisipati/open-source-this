import { test, expect, type Page } from '@playwright/test';
import { C, SCENARIO, signIn, ready, expectNoSeriousA11y } from './helpers';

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

/**
 * C-003 #1: a scenario base whose ledger changed on or before its base date may count a recorded
 * round twice. The server flags it with `basis.scenarioStale`; Prism's example never sets it, so
 * the waterfall response is intercepted and answered for exactly the question the page asked.
 */
async function stubWaterfall(page: Page, scenarioStale: boolean) {
  await page.route('**/api/companies/*/waterfall?*', async (route) => {
    const res = await route.fetch();
    const body = await res.json();
    const q = new URL(route.request().url()).searchParams;
    body.exitValue = q.get('exitValue');
    body.expenses = q.get('expenses');
    body.optionsTreatment = q.get('options');
    body.basis = { ...body.basis, kind: 'scenario', scenarioId: q.get('scenarioId'), scenarioName: 'Series A — base case', scenarioStale };
    await route.fulfill({ response: res, json: body });
  });
}

test('exit on a stale scenario base warns about double counting and links to the scenario', async ({ page }) => {
  await stubWaterfall(page, true);
  await page.goto(`${C}/exit?value=45000000&scenario=${SCENARIO}`);
  await ready(page, 'Exit waterfall');
  const banner = page.getByRole('alert').filter({ hasText: 'This scenario’s base changed after it was saved' });
  await expect(banner).toBeVisible();
  await expect(banner).toContainText('if its round is already in the ledger, those shares are counted twice. Open the scenario to review.');
  await expect(page.getByText('Server verified')).toBeVisible();
  await expectNoSeriousA11y(page);
  await banner.getByRole('link', { name: /Open scenario/ }).click();
  await expect(page).toHaveURL(new RegExp(`/rounds/${SCENARIO}$`));
});

test('exit on a fresh scenario base shows no stale warning', async ({ page }) => {
  await stubWaterfall(page, false);
  await page.goto(`${C}/exit?value=45000000&scenario=${SCENARIO}`);
  await ready(page, 'Exit waterfall');
  await expect(page.getByText('Server verified')).toBeVisible();
  await expect(page.getByText('This scenario’s base changed after it was saved')).toHaveCount(0);
});
