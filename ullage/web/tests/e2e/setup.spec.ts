import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, problem, withSession } from './helpers';

test.beforeEach(async ({ context }) => withSession(context));

test('simulator steps and tabs', async ({ page }) => {
  await page.goto('/setup');
  await expect(page.getByTestId('setup-clock')).toHaveText('Mon 23 Nov 06:00');
  await expect(page.getByRole('cell', { name: 'Northgate', exact: true }).first()).toBeVisible();
  await expectNoSeriousA11y(page, 'setup');

  const step = page.waitForRequest((r) => r.url().endsWith('/api/sim/step'));
  await page.getByRole('button', { name: '+6 h' }).click();
  expect((await step).postDataJSON()).toEqual({ hours: 6 });
  await expect(page.getByTestId('toast').first()).toContainText('Advanced 6 h. 3 deliveries landed.');
  await expect(page.getByTestId('setup-clock')).toHaveText('Mon 23 Nov 12:00');
  await expect(page.getByTestId('sim-clock')).toContainText('12:00 sim');

  // tabs follow the WAI-ARIA pattern
  await page.getByRole('tab', { name: /Sites/ }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tab', { name: /Terminals/ })).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('cell', { name: 'Eastline Supply' })).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('cell', { name: 'T-04' })).toBeVisible();
});

test('reset seed asks for confirmation', async ({ page }) => {
  await page.goto('/setup');
  await page.getByRole('button', { name: 'Reset seed' }).click();
  const dlg = page.getByRole('dialog', { name: 'Reset the simulation?' });
  await expect(dlg).toContainText('Loads and readings will be replaced.');
  await expectNoSeriousA11y(page, 'reset modal');
  const reset = page.waitForRequest((r) => r.url().endsWith('/api/sim/reset'));
  await dlg.getByRole('button', { name: 'Reset seed' }).click();
  await reset;
  await expect(page.getByTestId('toast').first()).toContainText('Simulation reset to seed 42.');
});

test('inline rack price edit: validation, save, failure', async ({ page }) => {
  await page.goto('/setup?tab=prices');
  const cell = page.getByRole('button', { name: /Rack price Terminal Brook/ });
  await expect(cell).toHaveText('2.3417');
  await expectNoSeriousA11y(page, 'setup prices');
  await cell.click();
  const input = page.getByRole('textbox', { name: /Rack price Terminal Brook/ });
  await input.fill('abc');
  await input.press('Enter');
  await expect(page.getByText('Enter a price like 2.3417')).toBeVisible();
  await input.fill('2.3500');
  const save = page.waitForRequest((r) => r.url().endsWith('/api/rack-prices/801') && r.method() === 'PATCH');
  await input.press('Enter');
  expect((await save).postDataJSON()).toEqual({ price_micros: 2350000 });
  await expect(page.getByTestId('toast').first()).toContainText('Rack price saved. Best Buy rankings updated.');

  await page.route('**/api/rack-prices/801', (r) => r.fulfill(problem(422, 'One or more fields are invalid.')));
  await page.getByRole('button', { name: /Rack price Terminal Brook/ }).click();
  await page.getByRole('textbox', { name: /Rack price Terminal Brook/ }).fill('2.4000');
  await page.getByRole('textbox', { name: /Rack price Terminal Brook/ }).press('Enter');
  await expect(page.getByRole('alert').filter({ hasText: 'Rack price not saved' })).toBeVisible();
  await page.getByRole('textbox', { name: /Rack price Terminal Brook/ }).press('Escape');
  await expect(page.getByRole('button', { name: /Rack price Terminal Brook/ })).toHaveText('2.3417');
});

test('step failure shows the error panel with retry', async ({ page }) => {
  await page.route('**/api/sim/step', (r) => r.fulfill(problem(500, 'Simulator busy.')));
  await page.goto('/setup');
  await page.getByRole('button', { name: '+1 h' }).click();
  await expect(page.getByRole('alert').filter({ hasText: "Couldn't step" })).toContainText("Couldn't step the simulator. Simulator busy.");
});
