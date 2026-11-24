import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, problem, seedLists, withSession, wav } from './helpers';

test.beforeEach(async ({ page, context }) => {
  await withSession(context);
  await seedLists(page);
  await page.goto('/voices');
  await expect(page.getByRole('heading', { level: 1, name: 'Voices' })).toBeVisible();
  await expect(page.locator('tbody tr[data-row]')).toHaveCount(5);
});

const zone = (page: import('@playwright/test').Page) => page.locator('[data-zone]');

test.skip('upload zone: idle, dragover, rejected (type, length, size), success then rename (cloning is off in this version)', async ({ page }) => {
  await expect(zone(page)).toHaveAttribute('data-zone', 'idle');
  await expect(page.getByText('Cloned speech carries an inaudible watermark. It stays on and cannot be turned off.')).toBeVisible();
  await expect(page.getByText('The clip is not kept. Only a conditioning blob is stored, and it cannot be played back.')).toBeVisible();

  // dragover (enhancement only)
  const dt = await page.evaluateHandle(() => new DataTransfer());
  await zone(page).dispatchEvent('dragenter', { dataTransfer: dt });
  await expect(zone(page)).toHaveAttribute('data-zone', 'dragover');
  await expect(page.getByText('Release to add this voice')).toBeVisible();
  await zone(page).dispatchEvent('dragleave', { dataTransfer: dt });
  await expect(zone(page)).toHaveAttribute('data-zone', 'idle');

  const input = page.locator('input[type="file"]');
  await input.setInputFiles({ name: 'notes.txt', mimeType: 'text/plain', buffer: Buffer.from('not audio') });
  await expect(zone(page)).toHaveAttribute('data-zone', 'rejected');
  await expect(page.getByTestId('zone-error')).toHaveText('That file is not audio we can read. Use wav, mp3, m4a, ogg or webm.');
  await expectNoSeriousA11y(page, 'zone rejected');

  await input.setInputFiles({ name: 'short.wav', mimeType: 'audio/wav', buffer: wav(3) });
  await expect(page.getByTestId('zone-error')).toHaveText('That clip is 3 s. Use 5 to 60 seconds.');

  await input.setInputFiles({ name: 'huge.wav', mimeType: 'audio/wav', buffer: Buffer.alloc(14 * 1024 * 1024) });
  await expect(page.getByTestId('zone-error')).toHaveText('That file is 14 MB. The limit is 10 MB.');

  // Server-side rejection copy is shown as-is (sniffed container).
  await page.route('**/api/voices', (r) =>
    r.request().method() === 'POST' ? r.fulfill(problem(415, 'That file is not audio we can read. Use wav, mp3, m4a, ogg or webm.')) : r.fallback(),
  );
  await input.setInputFiles({ name: 'fake.wav', mimeType: 'audio/wav', buffer: wav(8) });
  await expect(page.getByTestId('zone-error')).toHaveText('That file is not audio we can read. Use wav, mp3, m4a, ogg or webm.');
  await page.unroute('**/api/voices');
  await seedLists(page);

  // Success (Prism returns "Cloned voice 1"): toast, ok border, row in rename mode.
  await page.locator('body').click({ position: { x: 5, y: 880 } });
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('u');
  await (await chooser).setFiles({ name: 'me.wav', mimeType: 'audio/wav', buffer: wav(8) });
  await expect(page.getByTestId('toast').first()).toContainText('Voice added. Name it below.');
  await expect(zone(page)).toHaveAttribute('data-zone', 'success');
  const rename = page.getByLabel('New name for Cloned voice 1');
  await expect(rename).toBeFocused();
  await rename.fill('Grandfather clock');
  const req = page.waitForRequest((r) => /\/api\/voices\/7$/.test(r.url()) && r.method() === 'PATCH');
  await rename.press('Enter');
  expect((await req).postDataJSON()).toEqual({ name: 'Grandfather clock' });
  await expect(page.getByRole('row', { name: /Grandfather clock/ })).toBeVisible();
  await expect(zone(page)).toHaveAttribute('data-zone', 'idle', { timeout: 4000 });
});

test('preview toggles, delete names the fallback', async ({ page }) => {
  await page.route('**/api/voices/*/preview*', (r) => r.fulfill({ status: 200, contentType: 'audio/wav', body: wav(1.5, 24000) }));
  const warmRow = page.getByRole('row', { name: /^Warm Built-in/ });
  const btn = warmRow.getByRole('button', { name: 'Preview' });
  await btn.click();
  await expect(warmRow.getByRole('button', { name: 'Stop' })).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByText('Playing preview of Warm')).toBeAttached();
  await warmRow.getByRole('button', { name: 'Stop' }).click();
  await expect(warmRow.getByRole('button', { name: 'Preview' })).toHaveAttribute('aria-pressed', 'false');

  // Built-ins have no rename/delete.
  await expect(warmRow.getByRole('button', { name: 'Delete' })).toHaveCount(0);
  const clone = page.getByRole('row', { name: /Warm clone/ });
  await clone.focus();
  await page.keyboard.press('Delete');
  const dlg = page.getByRole('dialog', { name: 'Delete Warm clone?' });
  await expect(dlg).toContainText('Personas using it fall back to Warm.');
  const del = page.waitForRequest((r) => /\/api\/voices\/9$/.test(r.url()) && r.method() === 'DELETE');
  await dlg.getByRole('button', { name: 'Delete' }).click();
  await del;
  await expect(page.getByTestId('toast').first()).toContainText('Voice removed.');
  await expect(page.locator('tbody tr[data-row]')).toHaveCount(4);
});

test('error state', async ({ page }) => {
  await page.route('**/api/voices', (r) => r.abort('failed'));
  await page.reload();
  await expect(page.getByRole('alert')).toContainText('Could not load voices.');
});

test('cloning is off: no upload zone, a clear note instead', async ({ page }) => {
  await expect(page.getByTestId('cloning-off')).toContainText('Voice cloning is turned off');
  await expect(page.getByRole('button', { name: /Drop a clip/ })).toHaveCount(0);
});
