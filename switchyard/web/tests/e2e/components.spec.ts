import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, problem, withSession } from './helpers';
import { richCanvas } from './fixtures';

// Keyboard + ARIA behaviour of the shared components, exercised on real screens.
const journeys = [
  { id: 1, name: 'Onboarding', status: 'live', live_version: 3, has_unpublished_changes: false, entered_7d: 2741, converted_7d: 512, entered_daily: [410, 388, 402, 371, 395, 380, 395], updated_at: '2026-11-24T16:02:11Z' },
  { id: 2, name: 'Cart abandonment', status: 'draft', live_version: null, has_unpublished_changes: true, entered_7d: 0, converted_7d: 0, entered_daily: [0, 0, 0, 0, 0, 0, 0], updated_at: '2026-11-25T16:02:11Z' },
  { id: 3, name: 'Win-back', status: 'paused', live_version: 1, has_unpublished_changes: false, entered_7d: 90, converted_7d: 4, entered_daily: [10, 12, 14, 11, 15, 13, 15], updated_at: '2026-11-20T16:02:11Z' },
];

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('journeys table sorts by header and opens a journey from the keyboard', async ({ page }) => {
  await page.route('**/api/journeys', (r) => (r.request().method() === 'GET' ? r.fulfill({ json: journeys }) : r.fallback()));
  await page.goto('/journeys');
  const nameHeader = page.getByRole('columnheader', { name: 'Name' });
  await expect(nameHeader).toHaveAttribute('aria-sort', 'ascending');
  await expect(page.locator('tbody tr[data-row]').first()).toContainText('Cart abandonment');
  await nameHeader.getByRole('button').click();
  await expect(nameHeader).toHaveAttribute('aria-sort', 'descending');
  await expect(page.locator('tbody tr[data-row]').first()).toContainText('Win-back');
  await expect(page.getByRole('img', { name: /Entered per day, last 7 days: 410, 388/ })).toBeVisible();
  const first = page.locator('tbody tr[data-row]').first();
  await first.focus();
  await page.keyboard.press('ArrowDown');
  await expect(page.locator('tbody tr[data-row]').nth(1)).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/journeys\/1$/);
});

test('journeys: empty and error states use the spec copy', async ({ page }) => {
  await page.route('**/api/journeys', (r) => r.fulfill({ json: [] }));
  await page.goto('/journeys');
  await expect(page.getByRole('heading', { name: 'No journeys yet' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Start from a starter graph' })).toBeVisible();
  await expectNoSeriousA11y(page, 'journeys empty');
  await page.unroute('**/api/journeys');
  await page.route('**/api/journeys', (r) => r.fulfill(problem(500, 'boom')));
  await page.reload();
  await expect(page.getByRole('alert')).toContainText('Could not load journeys. Check your connection and try again.');
});

test('channel tabs move with arrow keys', async ({ page }) => {
  await page.goto('/messages');
  const email = page.getByRole('tab', { name: 'Email' });
  await expect(email).toHaveAttribute('aria-selected', 'true');
  await email.focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tab', { name: 'SMS' })).toBeFocused();
  await expect(page.getByRole('tab', { name: 'SMS' })).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('tabpanel', { name: 'SMS' })).toBeVisible();
  await page.keyboard.press('End');
  await expect(page.getByRole('tab', { name: 'Push' })).toBeFocused();
  await expect(page).toHaveURL(/channel=push/);
});

test('publish dialog traps focus, cancels on Escape and publishes with a toast', async ({ page }) => {
  await richCanvas(page);
  await page.goto('/journeys/1');
  const publish = page.getByRole('button', { name: 'Publish v4' });
  await publish.click();
  const dlg = page.getByRole('dialog', { name: 'Publish v4?' });
  await expect(dlg).toBeVisible();
  await expect(dlg).toHaveAttribute('aria-modal', 'true');
  await expect(dlg).toContainText('Graph valid');
  await expect(dlg).toContainText('212 profiles already in v3 finish on that version');
  await expectNoSeriousA11y(page, 'publish dialog');
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();
  await expect(publish).toBeFocused();
  await publish.click();
  await dlg.getByRole('button', { name: 'Publish v4' }).click();
  await expect(page.getByTestId('toast').first()).toContainText(/Published v\d+/);
});

test('? opens the shortcut list', async ({ page }) => {
  await page.goto('/journeys');
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  await page.keyboard.press('Shift+Slash');
  const dlg = page.getByRole('dialog', { name: 'Keyboard shortcuts' });
  await expect(dlg).toContainText('Undo, redo');
  await expectNoSeriousA11y(page, 'shortcuts');
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();
});
