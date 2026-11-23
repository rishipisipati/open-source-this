import { test, expect } from '@playwright/test';
import { signedIn, IDS } from './helpers';

test('picking a principal draws the map and opens a trace', async ({ page }) => {
  await signedIn(page, '#/reach');
  await expect(page.getByText('Pick someone to see what they can reach')).toBeVisible();
  await page.getByRole('option', { name: /Contractors/ }).click();
  await expect(page.getByTestId('reach-total')).toHaveText(/615 of 2,412/);
  const tile = page.getByRole('gridcell', { name: /^Finance, 840 files, Contractors reaches 0 percent, 120 blocked by label rule/ });
  await expect(tile).toBeVisible();
  await tile.click();
  const side = page.getByRole('complementary', { name: 'Reach details' });
  await expect(side.getByText('Confidential blocks external guests')).toBeVisible();
  await expect(side.getByText(/reaches\s+0\s+of\s+840\s+files/)).toBeVisible();
});

test('dragging a chip onto a tile previews the grant; Esc cancels', async ({ page }) => {
  await signedIn(page, `#/reach?p=${IDS.contractors}`);
  const chip = page.getByRole('option', { name: /Contractors/ });
  const tile = page.getByRole('gridcell', { name: /^Finance/ });
  await expect(tile).toBeVisible();
  const cb = (await chip.boundingBox())!;
  const tb = (await tile.boundingBox())!;
  const previewReq = page.waitForRequest((r) => r.url().endsWith('/api/reach/preview') && r.method() === 'POST');
  await page.mouse.move(cb.x + 20, cb.y + cb.height / 2);
  await page.mouse.down();
  await page.mouse.move(cb.x + 60, cb.y + 40, { steps: 5 });
  await page.mouse.move(tb.x + tb.width / 2, tb.y + tb.height / 2, { steps: 10 });
  const req = await previewReq;
  expect(req.postDataJSON()).toMatchObject({
    changes: [{ op: 'grant_add', principal_id: IDS.contractors, item_id: IDS.finance, role: 'viewer' }],
    map: { principal_id: IDS.contractors, folder_id: null },
  });
  await page.mouse.up();
  const side = page.getByRole('complementary', { name: 'Reach details' });
  await expect(side.getByText('Grant preview')).toBeVisible();
  await expect(side.getByTestId('impact-total')).toHaveText('+412 files');
  await expect(tile).toHaveAccessibleName(/preview: 412 more files, 49 percent after/);
  await page.keyboard.press('Escape');
  await expect(side.getByText('Grant preview')).toBeHidden();
});

test('keyboard: pick up a chip, Enter on a tile previews, Ctrl+Enter commits', async ({ page }) => {
  await signedIn(page, `#/reach?p=${IDS.contractors}`);
  const chip = page.getByRole('option', { name: /Contractors/ });
  await chip.focus();
  await page.keyboard.press('Space');
  await expect(page.locator('#live-announcer')).toHaveText('Contractors picked up. Move to a folder and press Enter.');
  const tile = page.getByRole('gridcell', { name: /^Finance/ });
  await tile.focus();
  await page.keyboard.press('Enter');
  const side = page.getByRole('complementary', { name: 'Reach details' });
  await expect(side.getByTestId('impact-total')).toHaveText('+412 files');
  // Role change re-runs the preview.
  const again = page.waitForRequest((r) => r.url().endsWith('/api/reach/preview') && (r.postDataJSON() as { changes: { role: string }[] }).changes[0]?.role === 'editor');
  await side.getByRole('combobox', { name: /Role for Contractors/ }).selectOption('editor');
  await again;
  await expect(side.getByTestId('impact-total')).toHaveText('+412 files');
  const commit = page.waitForRequest((r) => r.url().endsWith('/api/grants') && r.method() === 'POST');
  await page.keyboard.press('Control+Enter');
  expect((await commit).postDataJSON()).toMatchObject({ principal_id: IDS.contractors, item_id: IDS.finance, role: 'editor', if_policy_version: 412 });
  await expect(page.getByText('Granted Viewer on Finance to Contractors')).toBeVisible();
});

test('exposures button opens the list in the side panel', async ({ page }) => {
  await signedIn(page, `#/reach?p=${IDS.contractors}`);
  await page.getByRole('button', { name: 'No exposures' }).click();
  await expect(page.getByRole('complementary', { name: 'Reach details' }).getByText('Exposures')).toBeVisible();
});
