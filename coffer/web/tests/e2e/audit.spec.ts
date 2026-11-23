import { test, expect } from '@playwright/test';
import { signedIn } from './helpers';

test('filters by action, pages with Load more and opens the detail drawer', async ({ page }) => {
  await signedIn(page, '#/audit');
  const grid = page.getByRole('grid', { name: 'Audit events' });
  await expect(grid.getByText('Granted Viewer on /Finance to Contractors')).toBeVisible();
  await expect(page.getByRole('search').getByText('Showing 1 of 312')).toBeVisible();
  await page.keyboard.press('f');
  await expect(page.getByRole('button', { name: /Action/ })).toBeFocused();
  await page.keyboard.press('Enter');
  const req = page.waitForRequest((r) => r.url().includes('/api/audit') && r.url().includes('action=grant.create'));
  await page.getByRole('checkbox', { name: 'grant.create' }).check();
  await req;
  await expect(page.getByRole('button', { name: 'Clear filters' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('group', { name: 'Actions' })).toBeHidden();
  const more = page.waitForRequest((r) => r.url().includes('/api/audit') && r.url().includes('cursor='));
  await page.getByRole('button', { name: 'Load more' }).click();
  await more;
  await grid.getByRole('row', { name: /Granted Viewer/ }).first().click();
  const drawer = page.getByRole('dialog', { name: 'Granted Viewer on /Finance to Contractors' });
  await expect(drawer.getByText('files_gained')).toBeVisible();
  await expect(drawer.getByText('412')).toBeVisible();
});
