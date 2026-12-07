import { test, expect, failApi } from './fixtures';

test('tests table: keyboard j/k, Enter opens detail, / focuses search', async ({ authed: page }) => {
  await page.goto('/tests');
  const grid = page.getByRole('grid', { name: 'Tests' });
  await expect(grid.getByRole('row')).toHaveCount(2);
  await expect(page.getByText(/452 of 452/)).toBeVisible();
  await page.keyboard.press('/');
  await expect(page.getByRole('searchbox', { name: /Search tests/ })).toBeFocused();
  await page.keyboard.press('Escape');
  await page.keyboard.press('j');
  await expect(grid.getByRole('row').nth(1)).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/tests\/88$/);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('applies coupon after cart refresh');
  await page.keyboard.press('Backspace');
  await expect(page).toHaveURL(/\/tests$/);
});

test('filters send repeated query params and empty-filter state clears', async ({ authed: page }) => {
  await page.goto('/tests');
  await expect(page.getByRole('grid', { name: 'Tests' })).toBeVisible();
  const req = page.waitForRequest((r) => r.url().includes('/tests?') && r.url().includes('status=flaky'));
  await page.keyboard.press('s');
  await page.getByRole('group', { name: 'Status filter' }).getByLabel(/flaky/).check();
  await req;
  await page.keyboard.press('Escape');
  await page.route('**/api/v1/projects/*/tests?*', (r) =>
    r.fulfill({ json: { total: 452, matched: 0, next_offset: null, items: [] } }),
  );
  await page.getByRole('searchbox', { name: /Search tests/ }).fill('nothing-matches');
  await expect(page.getByText('No tests match these filters.')).toBeVisible();
  await page.unroute('**/api/v1/projects/*/tests?*');
  await page.getByRole('button', { name: 'Clear filters' }).first().click();
  await expect(page.getByRole('grid', { name: 'Tests' })).toBeVisible();
});

test('tests error state has retry and request id', async ({ authed: page }) => {
  await failApi(page, '**/api/v1/projects/*/tests?*');
  await page.goto('/tests');
  await expect(page.getByText("Couldn't load tests.")).toBeVisible();
  await expect(page.getByText('request id e2e-req-1')).toBeVisible();
});
