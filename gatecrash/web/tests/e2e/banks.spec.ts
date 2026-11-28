import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession } from './helpers';

// Banks: list (Table sort + rowNav), upload drawer (validate -> preview -> commit), detail (recalibrate, delete).
const CSV = 'stem,option_a,option_b,option_c,option_d,correct,topic,difficulty,explanation\nWhat is 2+2?,4,3,5,22,A,Math,easy,Basic sum.\n';

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('bank import: validate shows row errors, then a clean file commits', async ({ page }) => {
  await page.goto('/banks');
  await expect(page.getByRole('heading', { level: 1, name: 'Banks' })).toBeVisible();
  await page.keyboard.press('u');
  const drawer = page.getByRole('dialog', { name: 'Upload bank' });
  await expect(drawer).toBeVisible();
  await expect(drawer.getByRole('link', { name: 'Download sample CSV' })).toHaveAttribute('href', '/api/banks/sample.csv');

  // the mock's example validation has 8 row errors: import is blocked
  const v1 = page.waitForRequest((r) => r.url().endsWith('/api/banks/validate'));
  await drawer.getByLabel('Question bank file').setInputFiles({ name: 'chemistry_basics.csv', mimeType: 'text/csv', buffer: Buffer.from(CSV) });
  const req = await v1;
  expect(req.headers()['content-type']).toContain('text/csv');
  expect(req.postData()).toBe(CSV);
  await expect(drawer.getByText('112 valid')).toBeVisible();
  await expect(drawer.getByText('8 with errors')).toBeVisible();
  await expect(drawer.getByRole('table', { name: 'Rows that need fixes' })).toContainText('Row 14, options: need exactly 4, found 3');
  await expect(drawer.getByText('Fix the 8 errors and upload again. Imports are all or nothing.')).toBeVisible();
  await expect(drawer.getByRole('button', { name: 'Import 112 questions' })).toHaveAttribute('aria-disabled', 'true');
  await expect(drawer.getByLabel('Bank name')).toHaveValue('Chemistry basics');
  await expect(page.getByText('8 rows need fixes.')).toBeAttached();
  await expectNoSeriousA11y(page, 'import preview with errors');

  // a clean file: commit with the chosen name
  await page.route('**/api/banks/validate', async (route) => {
    const res = await route.fetch();
    const body = await res.json();
    await route.fulfill({ response: res, json: { ...body, ok: true, error_rows: 0, valid_rows: 1, total_rows: 1, errors: [], errors_more: 0 } });
  });
  await drawer.getByRole('button', { name: 'Choose a different file' }).click();
  await drawer.getByLabel('Question bank file').setInputFiles({ name: 'chemistry_basics.csv', mimeType: 'text/csv', buffer: Buffer.from(CSV) });
  await drawer.getByLabel('Bank name').fill('Chemistry');
  const commit = page.waitForRequest((r) => r.url().includes('/api/banks?') && r.method() === 'POST');
  await drawer.getByRole('button', { name: 'Import 1 questions' }).click();
  const c = await commit;
  expect(new URL(c.url()).searchParams.get('name')).toBe('Chemistry');
  expect(c.postData()).toBe(CSV);
  await expect(page.getByTestId('toast').first()).toContainText('Imported 40 questions.');
  await expect(drawer).toBeHidden();
});

test('banks table sorts and opens a bank from the keyboard; detail recalibrates and deletes', async ({ page }) => {
  await page.goto('/banks');
  const name = page.getByRole('columnheader', { name: 'Name' });
  await expect(name).toHaveAttribute('aria-sort', 'ascending');
  await name.getByRole('button').click();
  await expect(name).toHaveAttribute('aria-sort', 'descending');
  const first = page.locator('tbody tr[data-row]').first();
  await first.focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/banks\/1$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Web & Systems Engineering' })).toBeVisible();
  await expect(page.getByRole('table', { name: /Questions in/ })).toContainText('Which HTTP status code');

  // sorting is server-side
  const sorted = page.waitForRequest((r) => r.url().includes('/items') && r.url().includes('sort=difficulty'));
  await page.getByRole('columnheader', { name: 'Difficulty' }).getByRole('button').click();
  expect(new URL((await sorted).url()).searchParams.get('order')).toBe('asc');

  await page.getByRole('button', { name: 'Recalibrate' }).click();
  await expect(page.getByTestId('toast').first()).toContainText(/Recalibrated: \d+ items moved, largest shift/);

  const del = page.getByRole('button', { name: 'Delete bank' });
  await del.click();
  const dlg = page.getByRole('dialog', { name: 'Delete this bank?' });
  await expect(dlg).toContainText('Its rides and results are deleted too.');
  await expectNoSeriousA11y(page, 'delete confirm');
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();
  await expect(del).toBeFocused();
  await del.click();
  const gone = page.waitForResponse((r) => r.url().endsWith('/api/banks/1') && r.request().method() === 'DELETE');
  await dlg.getByRole('button', { name: 'Delete bank' }).click();
  expect((await gone).status()).toBe(204);
  await expect(page).toHaveURL(/\/banks$/);
});

test('progress: bank select, rating chart and rides table link to results', async ({ page }) => {
  await page.goto('/progress');
  await expect(page.getByRole('heading', { level: 1, name: 'Progress' })).toBeVisible();
  await expect(page.getByLabel(/Bank/)).toHaveValue('1');
  await expect(page).toHaveURL(/bank=1/);
  await expect(page.getByText('Current rating')).toBeVisible();
  await expect(page.getByRole('img', { name: /Rating by ride on Web & Systems Engineering/ })).toBeVisible();
  const row = page.getByRole('table', { name: /Rides on/ }).locator('tbody tr[data-row]').first();
  await row.focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/rides\/42$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Ride results' })).toBeVisible();
  // expand a gate's explanation from the keyboard
  const gate = page.getByRole('table', { name: 'Gate by gate' }).locator('tbody tr[data-row]').first();
  await gate.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByText('404 means Not Found.')).toBeVisible();
});

test('garage: digits pick a bank, brackets change pips, empty state', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: 'Garage' })).toBeVisible();
  await page.keyboard.press(']');
  await expect(page.getByRole('radio', { name: '6 pips' })).toHaveAttribute('aria-checked', 'true');
  const pips = page.getByRole('radio', { name: '6 pips' });
  await pips.focus();
  await page.keyboard.press('End');
  await expect(page.getByRole('radio', { name: '10 pips' })).toBeFocused();
  await expect(page.getByRole('radio', { name: '10 pips' })).toHaveAttribute('aria-checked', 'true');
  await page.route('**/api/banks', (r) => r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ items: [], last_ride: null }) }));
  await page.reload();
  await expect(page.getByText('No question banks yet.')).toBeVisible();
  await page.getByRole('link', { name: 'Go to Banks' }).click();
  await expect(page).toHaveURL(/\/banks$/);
});
