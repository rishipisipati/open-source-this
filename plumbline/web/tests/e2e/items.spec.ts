import { expect, test } from '@playwright/test';
import { asStaff, expectAccessible, toast } from './helpers';

test.beforeEach(async ({ context, baseURL }) => asStaff(context, baseURL!));

test('items table, keyboard selection, stats strip and explain', async ({ page }) => {
  await page.goto('/items');
  const grid = page.getByRole('grid', { name: 'Item bank' });
  await expect(grid.getByRole('row', { name: /PL-0142/ })).toBeVisible();
  await expect(page.getByText('240 items')).toBeVisible();
  await expectAccessible(page, 'items');
  await page.keyboard.press('j');
  const strip = page.getByRole('region', { name: 'Selected item statistics' });
  await expect(strip.getByRole('button', { name: 'p-value 0.71. Explain' })).toBeVisible();
  await page.keyboard.press('e');
  const panel = page.getByRole('dialog', { name: 'Explain p-value' });
  await expect(panel).toBeVisible();
  await expect(panel.getByText('p = correct / n')).toBeVisible();
  await expect(panel.getByText('71% of candidates chose the key.')).toBeVisible();
  await expectAccessible(page, 'explain panel');
  await page.keyboard.press('Escape');
  await expect(panel).toBeHidden();
  // `/` focuses search, filters send query params
  await page.keyboard.press('/');
  await expect(page.getByRole('searchbox').or(page.getByLabel('Search items'))).toBeFocused();
  const req = page.waitForRequest((r) => r.url().includes('/api/items?') && r.url().includes('q=PL-0142'));
  await page.keyboard.type('PL-0142');
  await req;
});

test('item drawer: locked approved item, status transition with required comment', async ({ page }) => {
  await page.goto('/items');
  await page.getByRole('grid', { name: 'Item bank' }).getByRole('row', { name: /PL-0142/ }).dblclick();
  const drawer = page.getByRole('dialog', { name: 'PL-0142' });
  await expect(drawer).toBeVisible();
  await expect(drawer.getByText(/Approved items are content-locked/)).toBeVisible();
  await expect(drawer.getByLabel('Stem')).toBeDisabled();
  await expectAccessible(page, 'item editor');
  await drawer.getByLabel('Move to').selectOption('in_review');
  await drawer.getByRole('button', { name: 'Move to in review' }).click();
  await expect(drawer.getByText('A comment is required for every status change.')).toBeVisible();
  await drawer.getByLabel('Comment').fill('Distractor C needs a second look.');
  await drawer.getByRole('button', { name: 'Move to in review' }).click();
  await expect(toast(page).filter({ hasText: /Item PL-0142 moved to/ })).toBeVisible();
});

test('new item with n: validation, key via 1-4, create', async ({ page }) => {
  await page.goto('/items');
  await expect(page.getByRole('row', { name: /PL-0142/ })).toBeVisible();
  await page.keyboard.press('n');
  const drawer = page.getByRole('dialog', { name: 'New item' });
  await expect(drawer).toBeVisible();
  await drawer.getByRole('button', { name: /Create item/ }).click();
  await expect(drawer.getByText('Write the question stem.')).toBeVisible();
  await drawer.getByLabel('Stem').fill('Which change limits blast radius of a bad deploy?');
  for (const [l, t] of [['A', 'Canary release'], ['B', 'Big-bang release'], ['C', 'Skip tests'], ['D', 'Disable alarms']]) await drawer.locator(`#opt-${l}`).fill(t);
  await drawer.getByLabel('Option A is the key').focus();
  await page.keyboard.press('1');
  await expect(drawer.getByLabel('Option A is the key')).toBeChecked();
  await page.keyboard.press('Control+Enter');
  await expect(toast(page).filter({ hasText: /Item PL-0142 created\./ })).toBeVisible();
});

test('items error state with retry', async ({ page }) => {
  await page.route(/\/api\/items\?/, (r) => r.fulfill({ status: 500, body: '{}' }));
  await page.goto('/items');
  await expect(page.getByText('Could not load items')).toBeVisible();
  await expect(page.getByText('The server returned an error. Check that the API is running, then retry.')).toBeVisible();
  await page.unroute(/\/api\/items\?/);
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(page.getByRole('row', { name: /PL-0142/ })).toBeVisible();
});
