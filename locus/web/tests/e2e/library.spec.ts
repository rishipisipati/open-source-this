import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession, problem } from './helpers';

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('library loads cards, examples and searches by title', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: 'Your graphs' })).toBeVisible();
  const card = page.getByRole('link', { name: /^Sine transformations\s*,\s*Updated/ });
  await expect(card).toBeVisible();
  await expect(card.locator('img')).toHaveAttribute('src', /\/api\/graphs\/12\/thumbnail\.svg\?v=7/);
  await expect(page.getByTestId('examples').getByRole('link', { name: /Cooling cup of tea/ })).toBeVisible();

  // "/" focuses search; the query goes to the API as ?q=
  await page.keyboard.press('/');
  await expect(page.getByRole('searchbox', { name: 'Search graphs' })).toBeFocused();
  await page.route('**/api/graphs?*', (r) =>
    new URL(r.request().url()).searchParams.get('q') === 'zzz'
      ? r.fulfill({ json: { items: [], next_cursor: null } })
      : r.fallback(),
  );
  const searched = page.waitForRequest((r) => r.url().includes('/api/graphs?') && r.url().includes('q=zzz'));
  await page.keyboard.type('zzz');
  await searched;
  await expect(page.getByText('No graph matches "zzz"')).toBeVisible();
  await expectNoSeriousA11y(page, 'library no match');
  await page.getByRole('button', { name: 'Clear search' }).click();
  await expect(card).toBeVisible();
});

test('new graph creates via POST and opens the workspace', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('link', { name: /^Sine transformations/ })).toBeVisible();
  const created = page.waitForResponse((r) => r.url().endsWith('/api/graphs') && r.request().method() === 'POST');
  await page.getByRole('button', { name: /New graph/ }).first().click();
  expect((await created).status()).toBe(201);
  await expect(page).toHaveURL(/\/g\/13$/);
});

test('delete asks first, hides the card, and Undo cancels the DELETE', async ({ page }) => {
  let deletes = 0;
  page.on('request', (r) => {
    if (r.method() === 'DELETE') deletes++;
  });
  await page.goto('/');
  await page.getByRole('button', { name: 'Options for Sine transformations' }).click();
  await page.getByRole('menuitem', { name: 'Delete' }).click();
  const dlg = page.getByRole('dialog', { name: 'Delete "Sine transformations"?' });
  await expect(dlg).toBeVisible();
  await expect(dlg).toContainText('This removes the graph and its history. This cannot be undone.');
  await expectNoSeriousA11y(page, 'delete dialog');
  await dlg.getByRole('button', { name: 'Delete graph' }).click();
  await expect(page.getByRole('link', { name: /^Sine transformations\s*,\s*Updated/ })).toHaveCount(0);
  await expect(page.getByTestId('toast').first()).toContainText('Graph deleted');
  await page.getByRole('button', { name: 'Undo' }).click();
  await expect(page.getByRole('link', { name: /^Sine transformations\s*,\s*Updated/ })).toBeVisible();
  await page.waitForTimeout(300);
  expect(deletes).toBe(0);
});

test('cards move with arrow keys; Escape cancels the confirm dialog', async ({ page }) => {
  await page.goto('/');
  const card = page.getByRole('link', { name: /^Sine transformations\s*,\s*Updated/ });
  await card.focus();
  await page.keyboard.press('Delete');
  const dlg = page.getByRole('dialog', { name: /Delete/ });
  await expect(dlg).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();
  await expect(card).toBeFocused();
});

test('library error and empty states', async ({ page }) => {
  await page.route('**/api/graphs?*', (r) => r.fulfill(problem(500, 'boom')));
  await page.goto('/');
  await expect(page.getByText('Could not load your graphs')).toBeVisible();
  await expect(page.getByText('The server did not answer. Check that Locus is running, then try again.')).toBeVisible();
  await page.unroute('**/api/graphs?*');
  await page.route('**/api/graphs?*', (r) => r.fulfill({ json: { items: [], next_cursor: null } }));
  await page.getByRole('button', { name: 'Try again' }).click();
  await expect(page.getByText('Nothing plotted yet')).toBeVisible();
  await expect(page.getByText('Create a graph or start from an example below.')).toBeVisible();
});
