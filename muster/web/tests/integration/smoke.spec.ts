/**
 * Integration smoke against a REAL Muster stack (API + simulator + web). Run by the lead:
 *   SMOKE_BASE_URL=http://localhost:8080 SMOKE_EMAIL=admin@muster.local SMOKE_PASSWORD=... npm run test:smoke
 * SMOKE_PASSWORD falls back to a *DEMO*PASSWORD* entry in ../.env.example when that file exists.
 */
import { expect, test, type Page } from '@playwright/test';
import { existsSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { dirname, resolve } from 'node:path';

const here = dirname(fileURLToPath(import.meta.url));
function demoPassword(): string | undefined {
  if (process.env.SMOKE_PASSWORD) return process.env.SMOKE_PASSWORD;
  const f = resolve(here, '../../../.env.example');
  if (!existsSync(f)) return undefined;
  const m = readFileSync(f, 'utf8').match(/^[A-Z_]*DEMO[A-Z_]*PASSWORD\s*=\s*"?([^"\n]+)"?/m);
  return m?.[1]?.trim();
}
const EMAIL = process.env.SMOKE_EMAIL ?? 'admin@muster.local';
const PASSWORD = demoPassword();

async function signIn(page: Page) {
  await page.goto('/signin');
  await page.getByLabel('Email').fill(EMAIL);
  await page.getByLabel('Password').fill(PASSWORD!);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { name: 'Fleet', level: 1 })).toBeVisible();
}

test.describe.configure({ mode: 'serial' });

test('real API: sign in, walk every screen, acknowledge an alert', async ({ page }) => {
  expect(PASSWORD, 'Set SMOKE_PASSWORD (no .env.example with a demo password was found)').toBeTruthy();
  const apiErrors: string[] = [];
  page.on('response', (r) => {
    if (r.url().includes('/api/') && r.status() >= 500) apiErrors.push(`${r.status()} ${r.request().method()} ${r.url()}`);
  });

  await test.step('sign in', () => signIn(page));

  await test.step('fleet grid is live', async () => {
    const grid = page.getByRole('grid', { name: /Fleet health, \d+ devices/ });
    await expect(grid).toBeVisible();
    expect(await grid.getByRole('gridcell').count()).toBeGreaterThan(50);
    await expect(page.locator('.conn.c-live')).toBeVisible({ timeout: 20_000 });
    await grid.getByRole('gridcell').first().click();
    const drawer = page.getByRole('dialog', { name: /details/ });
    await expect(drawer).toBeVisible();
    await expect(drawer.getByRole('img', { name: /CPU last 24 hours/ })).toBeVisible();
    await page.keyboard.press('Escape');
  });

  await test.step('device page', async () => {
    const id = await page.getByRole('gridcell').first().getAttribute('data-id');
    await page.goto(`/devices/${id}`);
    await expect(page.getByRole('heading', { name: 'Metrics' })).toBeVisible();
    await expect(page.getByRole('img', { name: /^CPU last 24h/ })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Pending patches' })).toBeVisible();
  });

  await test.step('alerts: acknowledge one (write action)', async () => {
    await page.goto('/alerts');
    const options = page.getByRole('listbox', { name: /Alerts/ }).getByRole('option');
    // the simulator injects incidents; give it time to open one if the inbox is empty
    await expect(options.first()).toBeVisible({ timeout: 45_000 });
    await expect(page.getByRole('heading', { level: 3, name: 'Rule' })).toBeVisible();
    const target = (await options.first().getAttribute('id'))!.replace(/^al-/, '');
    const ack = page.waitForResponse((r) => r.url().endsWith(`/api/alerts/${target}/ack`) && r.request().method() === 'POST');
    await page.getByRole('listbox', { name: /Alerts/ }).focus();
    await page.keyboard.press('a');
    const res = await ack;
    expect(res.status(), await res.text()).toBe(200);
    expect((await res.json()).state).toBe('acknowledged');
    await expect(page.getByRole('status').filter({ hasText: /^Acknowledged / })).toBeVisible();
  });

  await test.step('automation tabs', async () => {
    await page.goto('/automation/scripts');
    await expect(page.getByRole('textbox', { name: 'Script body' })).not.toHaveValue('');
    await page.getByRole('tab', { name: 'Runs' }).click();
    await expect(page).toHaveURL(/\/automation\/runs/);
    await expect(page.getByText(/Runs|No runs yet/).first()).toBeVisible();
    await page.getByRole('tab', { name: 'Monitors' }).click();
    await expect(page.getByRole('table')).toBeVisible();
    await expect(page.getByText(/Devices check in every \d+ s/)).toBeVisible();
  });

  await test.step('patches', async () => {
    await page.goto('/patches/catalogue');
    await expect(page.getByRole('table').or(page.getByText('No patches are waiting.'))).toBeVisible();
    await page.goto('/patches/rollouts');
    await expect(page.getByRole('progressbar').first()).toBeVisible();
  });

  expect(apiErrors, apiErrors.join('\n')).toEqual([]);
});
