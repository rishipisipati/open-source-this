import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession } from './helpers';

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('filters, opens an entry in the drawer, loads older entries', async ({ page }) => {
  await page.goto('/audit');
  await expect(page.getByRole('heading', { level: 1, name: 'Audit log' })).toBeVisible();
  const row = page.locator('tbody tr[data-row]').first();
  await expect(row).toContainText('Overrode criterion');

  const byAction = page.waitForRequest((r) => r.url().includes('/api/audit') && r.url().includes('action=override_set'));
  await page.getByLabel('Action').selectOption({ label: 'Overrode criterion' });
  await byAction;
  await expect(page.getByLabel('User')).toContainText('K. Imani (Physician)');
  const byUser = page.waitForRequest((r) => r.url().includes('actor_id=2'));
  await page.getByLabel('User').selectOption({ label: 'J. Alvarez (Nurse)' });
  await byUser;

  await page.locator('body').press('/');
  await expect(page.getByLabel('Member ID')).toBeFocused();
  await page.keyboard.type('M-48');
  await expect(page.getByText('Enter a member ID like M-482913.')).toBeVisible();
  const byMember = page.waitForRequest((r) => r.url().includes('member_id=M-482913'));
  await page.keyboard.type('2913');
  await byMember;

  await row.focus();
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: 'Overrode criterion' });
  await expect(drawer).toBeVisible();
  await expect(drawer).toContainText('X-ray report from 2026-10 is in the provider portal printout.');
  await expect(drawer.getByRole('table')).toContainText('not found');
  await expectNoSeriousA11y(page, 'audit drawer');
  await page.keyboard.press('Escape');
  await expect(drawer).toBeHidden();
  await expect(row).toBeFocused();

  const older = page.waitForRequest((r) => r.url().includes('cursor=MjAyNi0xMi0zMFQxNTowNDowMFo7ODgxMg'));
  await page.getByRole('button', { name: 'Load older entries' }).click();
  await older;

  await page.getByRole('button', { name: 'Clear filters' }).first().click();
  await expect(page.getByLabel('Member ID')).toHaveValue('');
});

test('empty and filtered-empty states', async ({ page }) => {
  await page.route(/\/api\/audit/, (r) => r.fulfill({ json: { items: [], next_cursor: null } }));
  await page.goto('/audit');
  await expect(page.getByText('No entries yet.')).toBeVisible();
  await page.getByLabel('Action').selectOption({ label: 'Denied' });
  await expect(page.getByText('No entries match these filters.')).toBeVisible();
});
