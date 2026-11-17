import { expect, test } from './fixtures';

test('item bank: filters hit the API, histogram, keyboard preview drawer', async ({ authed: page }) => {
  await page.goto('/items');
  await expect(page.getByRole('heading', { level: 1, name: 'Item bank' })).toBeVisible();
  const grid = page.getByRole('grid', { name: 'Items' });
  await expect(grid.locator('tbody tr')).toHaveCount(1);
  await expect(page.getByRole('img', { name: /Difficulty histogram of 9 items/ })).toBeVisible();

  const req = page.waitForRequest((r) => r.url().includes('/api/v1/items?') && r.url().includes('domain=fractions') && r.url().includes('grade=3'));
  await page.getByRole('checkbox', { name: 'Fractions' }).check();
  await page.getByRole('button', { name: 'Grade 3' }).click();
  await req;
  await expect(page.getByRole('button', { name: 'Grade 3' })).toHaveAttribute('aria-pressed', 'true');

  const sorted = page.waitForRequest((r) => r.url().includes('sort=-b'));
  await page.getByRole('button', { name: 'b', exact: true }).click();
  await sorted;

  await page.getByRole('button', { name: 'Show as table' }).click();
  await expect(page.getByRole('table').filter({ has: page.getByText('Items per difficulty bin and domain') })).toBeVisible();

  await page.locator('h1').click();
  await page.keyboard.press('j');
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: 'Item FS-0412' });
  await expect(drawer).toBeVisible();
  await expect(drawer.getByText('What is 3/4 of 12?')).toBeVisible();
  await expect(drawer.getByRole('listitem').filter({ hasText: 'Answer' })).toContainText('9');
  await expect(drawer.getByText('Fraction of a set')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(drawer).toBeHidden();
});

test('item bank: teachers see Generate more disabled with a note', async ({ authed: page }) => {
  await page.goto('/items');
  await expect(page.getByRole('button', { name: 'Generate more' })).toHaveAttribute('aria-disabled', 'true');
  await expect(page.getByText('Only admins can generate items.')).toBeVisible();
});

test('item bank: admin generates items', async ({ authed: page }) => {
  await page.route('**/api/v1/auth/me', async (r) => {
    const res = await r.fetch();
    await r.fulfill({ response: res, json: { ...(await res.json()), role: 'admin', name: 'Ari Admin' } });
  });
  await page.goto('/items');
  await page.getByRole('button', { name: 'Generate more' }).click();
  const dlg = page.getByRole('dialog', { name: 'Generate more items' });
  await expect(dlg.getByLabel('Template')).toHaveValue('fraction-of-set');
  await dlg.getByLabel('How many').fill('20');
  const gen = page.waitForRequest((r) => r.url().includes('/generate'));
  await dlg.getByRole('button', { name: 'Generate' }).click();
  expect((await gen).postDataJSON()).toEqual({ count: 20 });
  await expect(page.getByText(/Added 1 items from Fraction of a set\. They have not been administered yet\./)).toBeVisible();
});

test('item bank: error and empty states', async ({ authed: page }) => {
  await page.route('**/api/v1/items?*', (r) => r.fulfill({ json: { items: [], total: 0, page: 1, page_size: 50 } }));
  await page.goto('/items');
  await expect(page.getByText('No items match these filters.')).toBeVisible();
  await page.unroute('**/api/v1/items?*');
  await page.route('**/api/v1/items?*', (r) => r.fulfill({ status: 500, body: '' }));
  await page.getByRole('button', { name: 'Reset filters' }).first().click();
  await page.getByRole('checkbox', { name: 'Ratio', exact: true }).check();
  await expect(page.getByRole('alert')).toContainText('Could not load the item bank. Try again.');
});
