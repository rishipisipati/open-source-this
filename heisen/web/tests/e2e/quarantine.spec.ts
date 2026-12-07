import { test, expect } from './fixtures';

test('quarantine tabs with counts, arrow keys, needs-owner sorted first', async ({ authed: page }) => {
  await page.route('**/api/v1/projects/*/quarantines?*', async (r) => {
    const res = await r.fetch();
    const body = await res.json();
    const owned = body.items[0];
    const unowned = {
      ...owned,
      id: 99,
      owner: null,
      source: 'policy',
      test: { ...owned.test, id: 7, name: 'policy pick' },
    };
    await r.fulfill({ response: res, json: { ...body, items: [owned, unowned] } });
  });
  await page.goto('/quarantine');
  const tabs = page.getByRole('tablist', { name: 'Quarantine state' });
  await expect(tabs.getByRole('tab', { name: /Active 9/ })).toHaveAttribute('aria-selected', 'true');
  const rows = page.getByRole('tabpanel').locator('tbody tr');
  await expect(rows.first()).toContainText('needs owner');
  await expect(rows.first()).toContainText('policy pick');
  await tabs.getByRole('tab', { name: /Active/ }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(tabs.getByRole('tab', { name: /Expiring/ })).toHaveAttribute('aria-selected', 'true');
  await expect(page).toHaveURL(/tab=expiring/);
  await page.keyboard.press('ArrowRight');
  await expect(page.getByText('These tests are back on the critical path.')).toBeVisible();
  await page.unrouteAll({ behavior: 'ignoreErrors' });
});

test('bulk release via selection and confirm', async ({ authed: page }) => {
  await page.goto('/quarantine');
  await page.getByRole('checkbox', { name: 'Select all' }).check();
  await page.getByRole('button', { name: 'Release' }).first().click();
  const modal = page.getByRole('alertdialog');
  await expect(modal).toContainText('block merges again');
  await modal.getByRole('button', { name: 'Release' }).click();
  await expect(page.getByRole('status').filter({ hasText: /^Released \d+ tests?\./ })).toBeVisible();
});

test('row extend and apply-policy drawer', async ({ authed: page }) => {
  await page.goto('/quarantine');
  await page.getByRole('button', { name: 'Extend', exact: true }).first().click();
  await page.getByRole('dialog').getByRole('button', { name: 'Extend', exact: true }).click();
  await expect(page.getByRole('status').filter({ hasText: /^Extended until/ })).toBeVisible();
  await page.getByRole('button', { name: 'Apply policy…' }).click();
  const drawer = page.getByRole('dialog', { name: 'Apply policy' });
  await expect(drawer.getByRole('slider', { name: 'Min flip rate' })).toBeVisible();
  await expect(drawer.getByRole('button', { name: /^Quarantine \d+ tests? for \d+ days$/ })).toBeVisible();
});

test('empty quarantine state', async ({ authed: page }) => {
  await page.route('**/api/v1/projects/*/quarantines?*', (r) =>
    r.fulfill({ json: { counts: { active: 0, expiring: 0, expired: 0 }, items: [] } }),
  );
  await page.goto('/quarantine');
  await expect(page.getByText('Nothing is hiding failures.')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Open Overview' })).toBeVisible();
});
