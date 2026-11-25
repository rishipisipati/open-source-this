import { test, expect, type Page } from '@playwright/test';
import { expectNoSeriousA11y, problem, withSession } from './helpers';

// Core flows against the Prism mock (static examples). Jobs are routed to finish so the UI can complete.
test.beforeEach(async ({ context }) => {
  await withSession(context);
});

async function finishJobs(page: Page) {
  await page.route('**/api/jobs/*', (r) =>
    r.fulfill({
      json: { id: Number(r.request().url().split('/').pop()), kind: 'production', status: 'succeeded', progress_done: 10, progress_total: 10, message: null, error: null, created_at: '2026-11-25T10:00:00Z', started_at: '2026-11-25T10:00:00Z', finished_at: '2026-11-25T10:00:05Z', result_id: 2 },
    }),
  );
}

test('search, save the search, review it as a batch, code with keys', async ({ page }) => {
  await page.goto('/search');
  await expect(page.getByRole('heading', { name: 'Saved searches' })).toBeVisible();
  await page.getByLabel('Query').fill('"penalty clause" AND invoice');
  await page.getByLabel('Query').press('Enter');
  const results = page.getByRole('list', { name: 'Search results' });
  await expect(results.getByRole('listitem').first()).toBeVisible();
  await expect(results.locator('mark').first()).toBeVisible();
  await expectNoSeriousA11y(page, 'search results');

  await page.getByRole('button', { name: 'Save search' }).click();
  const dlg = page.getByRole('dialog', { name: 'Save search' });
  await dlg.getByLabel('Name').fill('Penalty clause');
  const saved = page.waitForResponse((r) => r.url().endsWith('/api/saved-searches') && r.request().method() === 'POST');
  await dlg.getByRole('button', { name: 'Save search' }).click();
  expect((await saved).ok()).toBe(true);
  await expect(page.getByText(/^Saved search “/)).toBeVisible();

  const batch = page.waitForResponse((r) => r.url().endsWith('/api/batches') && r.request().method() === 'POST');
  await page.getByRole('button', { name: /^Review these/ }).click();
  expect((await batch).status()).toBe(201);
  await expect(page).toHaveURL(/\/review\?batch=\d+/);
  const queue = page.getByRole('listbox', { name: 'Documents in queue' });
  await expect(queue.getByRole('option').first()).toBeVisible();
  await expect(page.getByRole('heading', { level: 2 })).toBeVisible();
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);

  // keyboard coding: r, p then a, h, Enter
  await page.keyboard.press('r');
  await expect(page.getByRole('radio', { name: /Responsive/ }).first()).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('p');
  await expect(page.getByText('Basis: press a or w')).toBeVisible();
  await page.keyboard.press('a');
  await expect(page.getByRole('button', { name: /Privileged · AC/ })).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('h');
  await expect(page.getByRole('button', { name: /^Hot/ })).toHaveAttribute('aria-pressed', 'true');
  const put = page.waitForRequest((r) => /\/api\/documents\/\d+\/codes$/.test(r.url()) && r.method() === 'PUT');
  await page.keyboard.press('Enter');
  const body = (await put).postDataJSON() as { responsive: boolean; privileged: string; hot: boolean };
  expect(body).toMatchObject({ responsive: true, privileged: 'attorney_client', hot: true });
  await expect(page.getByText(/^Coded WIN-DOC-\d{6}/)).toBeVisible();
});

test('review: failed save rolls back with a Retry toast; thread, near-dup diff and Why panes', async ({ page }) => {
  await page.route('**/api/documents/*/codes', (r) => r.fulfill(problem(500, 'Database unavailable.')));
  await page.goto('/review?batch=7');
  await expect(page.getByRole('heading', { level: 2 })).toBeVisible();
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  // highlights come from server offsets
  await expect(page.locator('section[aria-label="Document"] mark').first()).toBeVisible();
  // thread tree
  await page.keyboard.press('t');
  const tree = page.getByRole('tree', { name: 'Thread' });
  await expect(tree.getByRole('treeitem')).toHaveCount(3);
  await expect(tree.locator('[aria-current="true"]')).toHaveCount(1);
  // Why
  await page.keyboard.press('w');
  await expect(page.getByRole('heading', { name: 'Why ranked here' })).toBeVisible();
  await expect(page.getByText('penalty clause', { exact: true })).toBeVisible();
  // diff modal (server ops)
  await page.keyboard.press('d');
  const diff = page.getByRole('dialog', { name: 'Differences from near-duplicate' });
  await expect(diff.locator('ins').first()).toBeVisible();
  await expect(diff.locator('del').first()).toBeVisible();
  await expectNoSeriousA11y(page, 'diff modal');
  await page.keyboard.press('Escape');
  await expect(diff).toBeHidden();
  // failed save -> rollback
  await page.keyboard.press('n');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert').filter({ hasText: "Couldn't save the code" })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Retry' })).toBeVisible();
  await page.keyboard.press('k');
  await expect(page.getByRole('radio', { name: /Not responsive/ })).toHaveAttribute('aria-checked', 'false');
});

test('privilege: confirm a suggestion and edit a log line', async ({ page }) => {
  await page.goto('/privilege');
  const row = page.locator('tbody tr[data-row]').first();
  await expect(row).toBeVisible();
  await row.focus();
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog');
  await expect(drawer.getByRole('heading', { name: 'Privilege rules' })).toBeVisible();
  const put = page.waitForRequest((r) => /\/codes$/.test(r.url()) && r.method() === 'PUT');
  await page.keyboard.press('w');
  expect(((await put).postDataJSON() as { privileged: string }).privileged).toBe('work_product');

  await page.getByRole('tab', { name: /Privilege log/ }).click();
  const desc = page.getByLabel(/^Description for WIN-DOC-/).first();
  await desc.fill('Email from outside counsel giving advice on the notice of default.');
  const patch = page.waitForRequest((r) => r.url().includes('/api/privilege/log/') && r.method() === 'PATCH');
  await desc.press('Enter');
  expect(((await patch).postDataJSON() as { description: string }).description).toContain('outside counsel');
  await expect(page.getByRole('link', { name: 'Export privilege log (CSV)' })).toHaveAttribute('href', '/api/privilege/log?format=csv');
  await expectNoSeriousA11y(page, 'privilege log');
});

test('productions: preview arithmetic, build, download link', async ({ page }) => {
  await finishJobs(page);
  let built = false;
  await page.route('**/api/productions', async (r) => {
    if (r.request().method() === 'POST') {
      built = true;
      return r.fallback();
    }
    if (!built) return r.fallback();
    return r.fulfill({ json: [{ id: 2, name: 'Second production', status: 'complete', source: { kind: 'saved_search', saved_search_id: 1, tag: null }, bates_prefix: 'WIN', start_number: 319, bates_begin: 'WIN000319', bates_end: 'WIN004529', doc_count: 4211, zip_bytes: 39845888, job_id: 42, created_at: '2026-11-25T10:00:00Z', built_at: '2026-11-25T10:02:00Z' }] });
  });
  await page.goto('/productions');
  await page.getByLabel('Name').fill('Second production');
  const card = page.getByRole('region', { name: 'What will be produced' });
  await expect(card).toBeVisible();
  await expect(card.getByText('equals')).toHaveCount(1);
  await page.getByRole('button', { name: /^Build production/ }).click();
  const dl = page.getByRole('link', { name: /^Download zip/ }).last();
  await expect(dl).toHaveAttribute('href', '/api/productions/2/download');
  await expect(page.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '100');
});

test('matter: demo reviewer, then an elusion test with its arithmetic', async ({ page }) => {
  await finishJobs(page);
  await page.goto('/matter?tab=validation');
  await expect(page.getByRole('heading', { name: 'Demo reviewer' })).toBeVisible();
  const demo = page.waitForRequest((r) => r.url().endsWith('/api/demo/auto-review'));
  await page.getByRole('button', { name: 'Run demo reviewer' }).click();
  expect((await demo).postDataJSON()).toMatchObject({ count: 200, error_rate: 0.05 });
  await expect(page.getByText('Demo reviewer finished coding')).toBeVisible();
  await page.getByRole('radio', { name: '600' }).click();
  const run = page.waitForRequest((r) => r.url().endsWith('/api/validations') && r.method() === 'POST');
  await page.getByRole('button', { name: 'Run elusion test' }).click();
  expect((await run).postDataJSON()).toMatchObject({ sample_size: 600 });
  await expect(page.getByText(/^Sampling: 0 of \d+ judged/)).toBeVisible();
  await expect(page.getByRole('link', { name: /^Review \d+ sampled docs$/ })).toHaveAttribute('href', /\/review\?batch=\d+/);
  // after the sample is judged the server completes the test; Refresh shows the arithmetic
  await page.getByRole('button', { name: 'Refresh' }).click();
  const result = page.getByRole('region', { name: 'Elusion test result' });
  await expect(result.getByText('Estimated recall')).toBeVisible();
  await expect(result.getByText(/^Wilson 95%:/)).toBeVisible();
  await expect(page.getByText(/demo corpus only/)).toBeVisible();
  await expectNoSeriousA11y(page, 'validation');
});

test('shortcut sheet opens with ? and g-chords navigate', async ({ page }) => {
  await page.goto('/matter');
  await expect(page.getByRole('heading', { level: 1, name: 'Matter' })).toBeVisible();
  await page.keyboard.press('?');
  await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeVisible();
  await page.keyboard.press('Escape');
  await page.keyboard.press('g');
  await page.keyboard.press('p');
  await expect(page).toHaveURL(/\/privilege$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Privilege' })).toBeVisible();
});
