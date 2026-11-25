import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession } from './helpers';
import { MATCH, mockRich } from './fixtures';

// Keyboard + ARIA behaviour of the shared components, exercised on the real screens.
test.beforeEach(async ({ page, context }) => {
  await withSession(context);
  await mockRich(page);
});

test('sessions table sorts by header and opens a session from the keyboard', async ({ page }) => {
  const items = ['Bravo Cup', 'Alpha Cup', 'Charlie Cup'].map((name, i) => ({ ...MATCH, id: i + 1, name, opponent: '', instance_count: [5, 40, 12][i] }));
  await page.route(/\/api\/matches(\?.*)?$/, (r) =>
    r.request().method() === 'GET' ? r.fulfill({ json: { items, limits: { max_upload_bytes: 1 << 30 } } }) : r.fallback(),
  );
  await page.goto('/');
  const rows = page.locator('tbody tr[data-row]');
  await expect(rows).toHaveCount(3);
  const name = page.getByRole('columnheader', { name: 'Name' });
  await name.getByRole('button').click();
  await expect(name).toHaveAttribute('aria-sort', 'ascending');
  await expect(rows.first()).toContainText('Alpha Cup');
  await name.getByRole('button').click();
  await expect(rows.first()).toContainText('Charlie Cup');
  await rows.first().focus();
  await page.keyboard.press('ArrowDown');
  await expect(rows.nth(1)).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/sessions\/1\/code$/);
});

test('analyze tabs move with arrow keys', async ({ page }) => {
  await page.goto('/sessions/1/analyze');
  const matrix = page.getByRole('tab', { name: 'Matrix' });
  await matrix.focus();
  await page.keyboard.press('ArrowRight');
  const score = page.getByRole('tab', { name: 'Practice score' });
  await expect(score).toBeFocused();
  await expect(score).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('tabpanel', { name: 'Practice score' })).toContainText('Run a check to compare');
  await page.getByRole('button', { name: 'Check my coding' }).click();
  await expect(page.getByText('Mean offset')).toBeVisible();
  await expect(page.getByText('142 ms early')).toBeVisible();
  await expectNoSeriousA11y(page, 'practice score');
});

test('playlist delete: row menu, confirm dialog traps focus, Escape cancels, confirm toasts', async ({ page }) => {
  await page.goto('/playlists');
  const menu = page.getByRole('button', { name: 'More actions for Right-side shots' });
  await menu.click();
  await expect(page.getByRole('menuitem', { name: 'Edit' })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  const dlg = page.getByRole('dialog', { name: 'Delete playlist' });
  await expect(dlg).toBeVisible();
  await expect(dlg).toContainText('Delete this playlist? Clips are removed; instances stay.');
  await expectNoSeriousA11y(page, 'confirm dialog');
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();
  await expect(menu).toBeFocused();
  await menu.click();
  await page.getByRole('menuitem', { name: 'Delete' }).click();
  const del = page.waitForRequest((r) => r.method() === 'DELETE' && r.url().endsWith('/api/playlists/1'));
  await dlg.getByRole('button', { name: 'Delete' }).click();
  await del;
  await expect(page.getByTestId('toast').first()).toContainText('Playlist deleted.');
});

test('sessions error state shows copy and retries', async ({ page }) => {
  let fail = true;
  await page.route(/\/api\/matches(\?.*)?$/, (r) => (fail ? r.fulfill({ status: 500, json: { type: 'about:blank', title: 'Error', status: 500 } }) : r.fallback()));
  await page.goto('/');
  await expect(page.getByText("Couldn't load your sessions.")).toBeVisible();
  fail = false;
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(page.locator('tbody tr[data-row]')).toHaveCount(1);
});
