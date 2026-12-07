import { test, expect } from '@playwright/test';
import { readFileSync, existsSync } from 'node:fs';
import { resolve } from 'node:path';

// Walks every screen against a REAL Heisen API and performs one write round-trip
// (quarantine a test with owner + reason, then release it).
// Credentials: HEISEN_EMAIL / HEISEN_PASSWORD, else parsed from handoff/status/backend.md or .env.example.
function creds(): { email: string; password: string } {
  let email = process.env.HEISEN_EMAIL;
  let password = process.env.HEISEN_PASSWORD;
  const sources = ['../handoff/status/backend.md', '../.env.example', '../api/.env.example'].map((p) =>
    resolve(p),
  );
  for (const f of sources) {
    if ((email && password) || !existsSync(f)) continue;
    const txt = readFileSync(f, 'utf8');
    email ??= /([\w.+-]+@[\w-]+\.[\w.-]+)/.exec(txt.match(/(?:EMAIL|email|admin)[^\n]*/)?.[0] ?? '')?.[1];
    password ??= /(?:PASSWORD|password)\s*[=:]\s*`?([^\s`'",]+)/.exec(txt)?.[1];
  }
  return { email: email ?? 'admin@heisen.local', password: password ?? 'heisen-demo' };
}

test('signs in, walks every screen, quarantines and releases a test', async ({ page }) => {
  const { email, password } = creds();
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));

  // Sign-in
  await page.goto('/');
  await expect(page).toHaveURL(/\/sign-in$/);
  await page.getByLabel('Email').fill(email);
  await page.getByLabel('Password', { exact: true }).fill(password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { name: 'Overview', level: 1 })).toBeVisible();

  const me = await (await page.request.get('/api/v1/me')).json();
  const slug: string = me.projects[0].slug;

  // Overview: KPIs, matrix rows, live simulator
  await expect(page.getByRole('region', { name: 'Flaky tests' })).toBeVisible();
  const grid = page.getByRole('grid', { name: /Flake matrix/ });
  await expect(grid.getByRole('row').first()).toBeVisible();
  const sim = page.getByRole('complementary', { name: 'Policy simulator' });
  await expect(sim.getByText(/\d+ in · \d+ out/)).toBeVisible();
  const preview = page.waitForResponse((r) => r.url().endsWith('/policy/preview') && r.ok());
  await page.getByRole('slider', { name: 'Min flip rate' }).focus();
  await page.keyboard.press('ArrowLeft');
  await preview;

  // Tests
  await page
    .getByRole('link', { name: /^Tests/ })
    .first()
    .click();
  const tests = page.getByRole('grid', { name: 'Tests' });
  await expect(tests.locator('tbody tr').first()).toBeVisible();

  // Pick a test without an open quarantine (prefer flaky).
  const list = await (await page.request.get(`/api/v1/projects/${slug}/tests?status=flaky&limit=100`)).json();
  let target = list.items.find((t: { quarantine: unknown }) => !t.quarantine);
  if (!target) {
    const all = await (await page.request.get(`/api/v1/projects/${slug}/tests?limit=100`)).json();
    target = all.items.find((t: { quarantine: unknown }) => !t.quarantine);
  }
  expect(target, 'a test without an open quarantine').toBeTruthy();

  // Test detail + write action
  await page.goto(`/tests/${target.id}`);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText(target.name);
  await expect(page.getByRole('img', { name: /^Last \d+ runs:/ })).toBeVisible();
  await page.getByRole('button', { name: 'Quarantine…' }).click();
  const drawer = page.getByRole('dialog', { name: /^Quarantine / });
  await drawer.getByLabel('Owner').fill('smoke-bot');
  await drawer.getByLabel('Reason').fill('Integration smoke: quarantine then release.');
  await drawer.getByRole('button', { name: '7d' }).click();
  await drawer.getByRole('button', { name: 'Quarantine', exact: true }).click();
  await expect(
    page.getByRole('status').filter({ hasText: /^Quarantined .* Owner: smoke-bot\./ }),
  ).toBeVisible();
  await expect(page.getByText('“Integration smoke: quarantine then release.”')).toBeVisible();

  await page.getByRole('button', { name: 'Release' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Release' }).click();
  await expect(page.getByRole('status').filter({ hasText: `Released ${target.name}.` })).toBeVisible();
  await expect(page.getByText('Not quarantined. Failures block merges.')).toBeVisible();

  // Runs + drawer
  await page.getByRole('link', { name: /^Runs/ }).first().click();
  const firstRun = page.locator('table.runs tbody tr').first();
  await expect(firstRun).toBeVisible();
  await firstRun.click();
  await expect(page.getByRole('dialog').getByText(/Attempt 1/)).toBeVisible();
  await page.keyboard.press('Escape');

  // Quarantine
  await page
    .getByRole('link', { name: /^Quarantine/ })
    .first()
    .click();
  await expect(page.getByRole('tablist', { name: 'Quarantine state' })).toBeVisible();
  await expect(page.getByRole('tabpanel')).toBeVisible();

  expect(errors, 'no uncaught page errors').toEqual([]);
});
