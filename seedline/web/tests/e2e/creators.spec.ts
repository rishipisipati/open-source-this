import { test, expect } from './fixtures';

test('creator table opens the drawer; notes save; Esc returns focus', async ({ authed: page }) => {
  await page.goto('/#/creators');
  const row = page.getByRole('row', { name: /@glowwithmaya/ });
  await expect(row).toBeVisible();
  await row.click();
  const drawer = page.getByRole('complementary', { name: 'Creator details' });
  await expect(drawer).toBeVisible();
  await expect(drawer.getByRole('heading', { name: '@glowwithmaya' })).toBeFocused();
  await expect(drawer.getByRole('heading', { name: 'ROI breakdown' })).toBeVisible();

  await page.keyboard.press('5');
  await drawer.getByRole('textbox', { name: 'Notes' }).fill('Posts within a week. Strong on serums.');
  const patch = page.waitForRequest((r) => /\/creators\/\d+$/.test(r.url()) && r.method() === 'PATCH');
  await drawer.getByRole('button', { name: 'Save note' }).click();
  expect((await patch).postDataJSON()).toEqual({ notes: 'Posts within a week. Strong on serums.' });
  await expect(page.getByText('Saved note')).toBeVisible();

  await page.keyboard.press('Escape');
  await expect(drawer).toHaveCount(0);
  await expect(row).toBeFocused();
});

test('sorting and filters query the API', async ({ authed: page }) => {
  await page.goto('/#/creators');
  await expect(page.getByRole('row', { name: /@glowwithmaya/ })).toBeVisible();
  const sorted = page.waitForRequest((r) => r.url().includes('/api/v1/creators?') && r.url().includes('sort=followers'));
  await page.getByRole('button', { name: 'Followers' }).click();
  await sorted;
  await expect(page.getByRole('columnheader', { name: /Followers/ })).toHaveAttribute('aria-sort', 'descending');
  const filtered = page.waitForRequest((r) => r.url().includes('tier=micro') && r.url().includes('tier=mid'));
  await page.getByRole('button', { name: /^Tier Any/ }).click();
  await page.getByLabel('micro', { exact: true }).check();
  await page.getByLabel('mid', { exact: true }).check();
  await filtered;
});
