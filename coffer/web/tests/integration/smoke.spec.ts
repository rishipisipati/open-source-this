import { test, expect } from '@playwright/test';

/**
 * Integration smoke against a REAL, seeded Coffer API (COFFER_SEED=fernhill).
 * Run: see playwright.integration.config.ts and handoff/status/frontend.md.
 */
const EMAIL = process.env.COFFER_E2E_EMAIL ?? 'admin@fernhill.example';
const PASSWORD = process.env.COFFER_E2E_PASSWORD ?? 'fernhill-demo-2026';

test.describe.configure({ mode: 'serial' });

test('signs in as the demo admin and walks every screen with seeded content', async ({ page }) => {
  const consoleErrors: string[] = [];
  page.on('pageerror', (e) => consoleErrors.push(String(e)));

  // Sign-in
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await page.getByLabel('Email').fill(EMAIL);
  await page.getByLabel('Password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Files' })).toBeVisible();

  // Files: seeded top-level folders in the tree and table
  const tree = page.getByRole('tree', { name: 'Folders' });
  await expect(tree.getByRole('treeitem', { name: /Finance/ }).first()).toBeVisible();
  const grid = page.getByRole('grid', { name: /Files in/ });
  const financeRow = grid.getByRole('row', { name: /Finance/ }).first();
  await expect(financeRow).toBeVisible();
  await expect(financeRow).toContainText('Confidential');
  await financeRow.focus();
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: 'Finance' });
  await expect(drawer).toBeVisible();
  await drawer.getByRole('tab', { name: /Access/ }).click();
  await expect(drawer.getByRole('listitem').first()).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(drawer).toBeHidden();

  // Reach: group Contractors from the seed
  await page.goto('/#/reach');
  await page.getByLabel('Filter principals').fill('Contractors');
  const chip = page.getByRole('option', { name: /Contractors/ }).first();
  await expect(chip).toBeVisible();
  await chip.click();
  await expect(page.getByTestId('reach-total')).toContainText('of');
  const financeTile = page.getByRole('gridcell', { name: /^Finance, / });
  await expect(financeTile).toBeVisible();
  await financeTile.click();
  await expect(page.getByRole('complementary', { name: 'Reach details' }).getByRole('list').first()).toBeVisible();

  // Agents: seeded "Support assistant", run a console query (writes a receipt)
  await page.goto('/#/agents');
  const agent = page.getByRole('option', { name: /Support assistant/ });
  await expect(agent).toBeVisible();
  await agent.click();
  await page.getByRole('textbox', { name: 'Query' }).fill('policy');
  await page.getByRole('button', { name: /Run as Support assistant/ }).click();
  await expect(page.getByRole('button', { name: /Receipt #r_/ })).toBeVisible();

  // Audit: seeded events
  await page.goto('/#/audit');
  const events = page.getByRole('grid', { name: 'Audit events' });
  await expect(events.getByRole('row').nth(1)).toBeVisible();
  await expect(page.getByRole('search').getByText(/Showing \d+ of [\d,]+/)).toBeVisible();

  // Policy: rule matrix and sources
  await page.goto('/#/policy');
  await expect(page.getByRole('switch', { name: /Confidential, External guests/ })).toBeVisible();
  await expect(page.getByRole('button', { name: /Scan now|Scanning/ }).first()).toBeVisible();

  expect(consoleErrors).toEqual([]);
});

test('write action: create a uniquely named folder, then move it to trash', async ({ page }) => {
  await page.goto('/');
  await page.getByLabel('Email').fill(EMAIL);
  await page.getByLabel('Password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  const grid = page.getByRole('grid', { name: /Files in/ });
  await expect(grid).toBeVisible();

  const name = `smoke-${Date.now()}`;
  await page.getByRole('button', { name: /New folder/ }).click();
  const modal = page.getByRole('dialog', { name: 'New folder' });
  await modal.getByLabel('Name').fill(name);
  await modal.getByRole('button', { name: 'Create folder' }).click();
  await expect(page.getByText(`Created folder ${name}`)).toBeVisible();
  const row = grid.getByRole('row', { name: new RegExp(name) });
  await expect(row).toBeVisible();

  // Clean up through the UI (soft delete).
  await row.focus();
  await page.keyboard.press('Delete');
  const confirm = page.getByRole('dialog', { name: `Move ${name} to trash?` });
  await confirm.getByRole('button', { name: 'Move to trash' }).click();
  await expect(page.getByText(`Moved ${name} to trash`)).toBeVisible();
  await expect(row).toBeHidden();
});
