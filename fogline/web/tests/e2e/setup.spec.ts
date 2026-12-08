import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, signIn } from './helpers';

test.describe('Setup', () => {
  test.beforeEach(async ({ context }) => {
    await signIn(context);
    await context.grantPermissions(['clipboard-read', 'clipboard-write'], { origin: 'http://127.0.0.1:5173' });
  });

  test('config is masked, copies, and the c key copies from the code block', async ({ page }) => {
    await page.goto('/#/setup');
    const code = page.getByLabel(/gamestate_integration_fogline\.cfg/);
    await expect(code).toContainText('"Fogline"');
    await expect(code).not.toContainText('3QpV1lV8mWcJ0fXo2b7yZQkq9u4tRrsA');
    await page.getByRole('button', { name: 'Reveal' }).click();
    await expect(code).toContainText('3QpV1lV8mWcJ0fXo2b7yZQkq9u4tRrsA');

    await page.getByRole('button', { name: 'Copy config' }).click();
    await expect(page.getByRole('status').filter({ hasText: 'Config copied' })).toBeVisible();
    expect(await page.evaluate(() => navigator.clipboard.readText())).toContain('"auth"');

    await code.focus();
    await page.keyboard.press('c');
    await expect(page.getByRole('status').filter({ hasText: 'Config copied' }).first()).toBeVisible();

    await expect(page.getByRole('region', { name: 'Connection' })).toContainText('No packets for 12s');
    await expect(page.getByRole('radiogroup', { name: 'Speed' })).toBeVisible();
    await expect(page.getByText('Running at 10x, 14:32 of game time.')).toBeVisible();
    await expectNoSeriousA11y(page);
  });

  test('thresholds: save disabled until changed, range validation, save succeeds', async ({ page }) => {
    await page.goto('/#/setup');
    const save = page.getByRole('button', { name: 'Save thresholds' });
    const gold = page.getByLabel('Unspent gold amount');
    await expect(gold).toHaveValue('2000');
    await expect(save).toHaveAttribute('aria-disabled', 'true');

    await gold.fill('100');
    await expect(save).not.toHaveAttribute('aria-disabled', 'true');
    await gold.press('Enter');
    await expect(gold).toHaveAttribute('aria-invalid', 'true');
    await expect(page.getByText('Enter a number from 500 to 6,000.')).toBeVisible();
    await expectNoSeriousA11y(page);

    await gold.fill('2500');
    await expect(gold).not.toHaveAttribute('aria-invalid', 'true');
    const put = page.waitForRequest((r) => r.method() === 'PUT' && r.url().endsWith('/api/setup/thresholds'));
    await gold.press('Enter');
    expect((await put).postDataJSON()).toMatchObject({ unspent_gold_amount: 2500, lh10_delta: 8 });
    await expect(page.getByRole('status').filter({ hasText: 'Thresholds saved' })).toBeVisible();
  });

  test('server validation errors show inline', async ({ page }) => {
    await page.route('**/api/setup/thresholds', (route) => {
      if (route.request().method() !== 'PUT') return route.continue();
      return route.fulfill({
        status: 422,
        contentType: 'application/problem+json',
        body: JSON.stringify({ type: 'x', title: 'Some values are out of range', status: 422, errors: [{ field: 'lh10_delta', message: 'Enter a number from 1 to 50.' }] }),
      });
    });
    await page.goto('/#/setup');
    await page.getByLabel('LH@10 difference').fill('9');
    await page.getByRole('button', { name: 'Save thresholds' }).click();
    await expect(page.getByText("Couldn't save thresholds. Check the values and try again.")).toBeVisible();
    await expect(page.getByLabel('LH@10 difference')).toHaveAttribute('aria-invalid', 'true');
  });

  test('rotate token confirm focuses cancel, then rotates', async ({ page }) => {
    await page.goto('/#/setup');
    await page.getByRole('button', { name: 'Rotate token' }).click();
    const dialog = page.getByRole('dialog', { name: 'Rotate the token?' });
    await expect(dialog).toContainText("You'll need to download the config again and restart Dota.");
    await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
    await dialog.getByRole('button', { name: 'Rotate token' }).click();
    await expect(page.getByRole('status').filter({ hasText: 'Token rotated' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Rotate token' })).toBeFocused();
  });

  test('simulator stop and speed change call the API', async ({ page }) => {
    await page.goto('/#/setup');
    const patch = page.waitForRequest((r) => r.method() === 'PATCH' && r.url().endsWith('/api/simulator'));
    await page.getByRole('radio', { name: '20x' }).click();
    expect((await patch).postDataJSON()).toEqual({ speed: 20 });
    const stop = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/api/simulator/stop'));
    await page.getByRole('button', { name: 'Stop' }).click();
    await stop;
    await expect(page.getByRole('status').filter({ hasText: 'Simulator stopped' })).toBeVisible();
  });
});
