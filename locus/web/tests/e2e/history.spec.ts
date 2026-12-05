import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession, GRAPH } from './helpers';

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('history previews the selected version over the current graph and shows the diff', async ({ page }) => {
  const evals: string[][] = [];
  page.on('request', (r) => {
    if (r.url().endsWith('/api/evaluate')) evals.push(r.postDataJSON().expressions.map((e: { text: string }) => e.text));
  });
  await page.goto(`${GRAPH}/history`);
  const list = page.getByRole('listbox', { name: 'Versions, newest first' });
  await expect(list.getByRole('option')).toHaveCount(2);
  await expect(list.getByRole('option', { name: /Before restoring version 2/ })).toHaveAttribute('aria-selected', 'true');
  // overlay = version geometry first, then current, both from /api/evaluate
  await expect.poll(() => evals.length).toBeGreaterThanOrEqual(2);
  expect(evals[0]).toEqual(['y = sin(x - 1)']);
  expect(evals[1]).toEqual(['a = 2', 'y = a sin(x)']);
  await expect(page.getByRole('application', { name: /compared with current/ })).toBeVisible();
  const diff = page.getByTestId('diff');
  await expect(diff.getByRole('listitem').first()).toHaveText('+ Added: a = 2');
  await expect(diff).toContainText('y = sin(x - 1)');
  await expect(diff).toContainText('y = a sin(x)');

  // keyboard: Down selects the older version, O cycles the preview mode
  await list.getByRole('option').first().focus();
  await page.keyboard.press('ArrowDown');
  await expect(list.getByRole('option', { name: /Added phase shift/ })).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('o');
  await expect(page.getByRole('radio', { name: 'Side by side' })).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByRole('application')).toHaveCount(2);
  await expectNoSeriousA11y(page, 'history side by side');
});

test('restore asks first, posts base_revision and reports success', async ({ page }) => {
  await page.goto(`${GRAPH}/history`);
  await expect(page.getByRole('option').first()).toBeVisible();
  await page.getByRole('button', { name: 'Restore this version' }).click();
  const dlg = page.getByRole('dialog', { name: 'Restore version 4?' });
  await expect(dlg).toContainText('Your current graph is saved as a snapshot first, so you can undo this.');
  const post = page.waitForRequest((r) => r.url().endsWith('/api/graphs/12/versions/4/restore'));
  await dlg.getByRole('button', { name: 'Restore' }).click();
  expect((await post).postDataJSON()).toEqual({ base_revision: 7 });
  await expect(page.getByTestId('toast').first()).toContainText('Version restored');
});

test('F2 renames a version in place', async ({ page }) => {
  await page.goto(`${GRAPH}/history`);
  const opt = page.getByRole('option', { name: /Added phase shift/ });
  await opt.click();
  await page.keyboard.press('F2');
  const input = page.getByLabel('Snapshot name');
  await expect(input).toBeFocused();
  await input.fill('Phase shift, final');
  const patch = page.waitForRequest((r) => r.url().endsWith('/api/graphs/12/versions/3') && r.method() === 'PATCH');
  await input.press('Enter');
  expect((await patch).postDataJSON()).toEqual({ label: 'Phase shift, final' });
  await expect(page.getByRole('option', { name: /Phase shift, final/ })).toBeVisible();
});

test('history empty state', async ({ page }) => {
  await page.route('**/api/graphs/12/versions', (r) => r.fulfill({ json: [] }));
  await page.goto(`${GRAPH}/history`);
  await expect(page.getByText('No versions yet')).toBeVisible();
  await expect(page.getByText('Press Ctrl S in the workspace to save a snapshot. Locus also saves a checkpoint when you pause.')).toBeVisible();
  await page.getByRole('button', { name: 'Back to graph' }).last().click();
  await expect(page).toHaveURL(new RegExp(`${GRAPH}$`));
});
