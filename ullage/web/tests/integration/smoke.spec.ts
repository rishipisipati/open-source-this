import { test, expect, type Page } from '@playwright/test';

// Walks every screen against a real API and performs write actions.
// Env: SMOKE_BASE_URL (web origin serving the SPA and /api), SMOKE_EMAIL, SMOKE_PASSWORD.
const EMAIL = process.env.SMOKE_EMAIL ?? 'admin@ullage.dev';
const PASSWORD = process.env.SMOKE_PASSWORD ?? 'ullage-demo-2026';

async function noErrorPanel(page: Page) {
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0, { timeout: 15_000 });
  await expect(page.locator('[data-state="error"]')).toHaveCount(0);
}

test('sign in, walk every screen, write', async ({ page }) => {
  const consoleErrors: string[] = [];
  page.on('pageerror', (e) => consoleErrors.push(e.message));

  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await page.getByLabel('Email').fill(EMAIL);
  await page.getByLabel('Password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page).toHaveURL(/\/inventory/);
  await expect(page.getByTestId('sim-clock')).toContainText('sim');

  // Inventory: rows from the seed, open a site drawer
  await expect(page.getByRole('heading', { level: 1, name: 'Inventory' })).toBeVisible();
  await noErrorPanel(page);
  const rows = page.locator('tbody tr[data-row]');
  await expect(rows.first()).toBeVisible();
  await rows.first().click();
  await expect(page.getByText('Why this runout time').first()).toBeVisible();
  await page.keyboard.press('Escape');

  // Best Buy: pick the first site, expect a ranked table
  await page.getByRole('link', { name: 'Best Buy' }).click();
  await page.getByLabel('Destination site').selectOption({ index: 1 });
  await noErrorPanel(page);
  await expect(page.locator('tbody tr[data-row]').first()).toBeVisible();

  // Dispatch: board renders lanes; place the first unassigned load with the keyboard
  await page.getByRole('link', { name: 'Dispatch' }).click();
  await noErrorPanel(page);
  await expect(page.locator('[data-lane]').first()).toBeVisible();
  let tray = page.getByTestId('tray').locator('[data-load]');
  if ((await tray.count()) === 0) {
    await page.getByRole('button', { name: 'Auto-suggest loads' }).click();
    await page.waitForTimeout(2500);
    tray = page.getByTestId('tray').locator('[data-load]');
  }
  if ((await tray.count()) > 0) {
    const card = tray.first();
    const code = (await card.getAttribute('data-load'))!;
    await card.focus();
    await page.keyboard.press('Enter');
    await expect(page.getByTestId('eval-panel')).toBeVisible();
    // walk forward an hour at a time until the server and board accept the slot
    let placed = false;
    for (let lane = 0; lane < 6 && !placed; lane++) {
      for (let h = 0; h < 14; h++) {
        await page.keyboard.press('Shift+ArrowRight');
        await page.waitForTimeout(350);
        const blocked = await page.getByText("Can't drop:").count();
        const checking = await page.getByTestId('eval-panel').getByText('checking').count();
        if (!blocked && !checking) {
          const patch = page.waitForResponse((r) => r.url().includes(`/api/loads/${code}`) && r.request().method() === 'PATCH');
          await page.keyboard.press('Enter');
          const res = await patch;
          placed = res.ok();
          break;
        }
      }
      if (!placed) await page.keyboard.press('ArrowDown');
    }
    expect(placed, 'a load was placed via PATCH /api/loads/{id}').toBe(true);
    await expect(page.getByTestId('toast').first()).toContainText(/placed on|Placed without a check/);
  }

  // Loads list
  await page.getByRole('link', { name: 'Loads' }).click();
  await noErrorPanel(page);
  await expect(page.getByRole('heading', { level: 1, name: 'Loads' })).toBeVisible();
  const loadRows = page.locator('tbody tr[data-row]');
  if (await loadRows.count()) {
    await loadRows.first().click();
    await expect(page.getByText('Status timeline')).toBeVisible();
    await page.keyboard.press('Escape');
  }

  // Setup: tabs + inline rack price edit (bump by 0.0001 then restore)
  await page.getByRole('link', { name: 'Setup' }).click();
  await noErrorPanel(page);
  for (const tab of ['Terminals', 'Trucks', 'Rack prices']) {
    await page.getByRole('tab', { name: new RegExp(tab) }).click();
    await noErrorPanel(page);
  }
  const price = page.getByRole('button', { name: /^Rack price / }).first();
  const original = (await price.textContent())!.trim();
  const bumped = (Number(original) + 0.0001).toFixed(4);
  await price.click();
  const input = page.getByRole('textbox', { name: /^Rack price / });
  await input.fill(bumped);
  const save = page.waitForResponse((r) => /\/api\/rack-prices\/\d+$/.test(r.url()) && r.request().method() === 'PATCH');
  await input.press('Enter');
  expect((await save).ok()).toBe(true);
  await expect(page.getByTestId('toast').first()).toContainText('Rack price saved');
  await expect(page.getByRole('button', { name: /^Rack price / }).first()).toHaveText(bumped);
  await page.getByRole('button', { name: /^Rack price / }).first().click();
  await page.getByRole('textbox', { name: /^Rack price / }).fill(original);
  await page.getByRole('textbox', { name: /^Rack price / }).press('Enter');
  await expect(page.getByRole('button', { name: /^Rack price / }).first()).toHaveText(original);

  expect(consoleErrors).toEqual([]);
});
