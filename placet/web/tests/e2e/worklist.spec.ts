import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, problem, withSession } from './helpers';

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('filters by status and search, sorts by due, opens a case from the keyboard', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: 'Worklist' })).toBeVisible();
  const row = page.locator('tbody tr[data-row]').first();
  await expect(row).toContainText('M-482913');
  await expect(row).toContainText('Ready to approve');

  const decided = page.waitForRequest((r) => r.url().includes('/api/cases?') && r.url().includes('status=decided'));
  await page.getByRole('radio', { name: /Decided/ }).click();
  await decided;
  await expect(page).toHaveURL(/status=decided/);

  // ] / [ switch filters
  const open = page.waitForRequest((r) => r.url().includes('/api/cases?') && r.url().includes('status=open'));
  await page.locator('body').press(']');
  await open;

  const search = page.waitForRequest((r) => r.url().includes('q=M-48'));
  await page.locator('body').press('/');
  await expect(page.getByLabel('Member ID or code')).toBeFocused();
  await page.keyboard.type('M-48');
  await search;

  const due = page.getByRole('columnheader', { name: 'Due' });
  await expect(due).toHaveAttribute('aria-sort', 'ascending');
  const desc = page.waitForRequest((r) => r.url().includes('sort=-due_at'));
  await due.getByRole('button').click();
  await desc;
  await expect(due).toHaveAttribute('aria-sort', 'descending');

  await page.getByLabel('Member ID or code').press('Escape');
  await page.locator('body').press('j');
  await expect(row).toBeFocused();
  await expect(row).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/cases\/1042$/);
  await expect(page.getByRole('heading', { level: 1, name: /M-482913/ })).toBeVisible();
});

test('empty, filtered-empty and error states', async ({ page }) => {
  await page.route(/\/api\/cases\?/, (r) =>
    r.fulfill({ json: { as_of: '2026-12-30T15:00:00Z', total: 0, counts: { open: 0, with_physician: 0, waiting_on_info: 0, decided: 0 }, items: [] } }),
  );
  await page.goto('/');
  await expect(page.getByText('No open requests. Start one with New request.')).toBeVisible();
  await page.getByLabel('Member ID or code').fill('Z99');
  await expect(page.getByText('No requests match this filter.')).toBeVisible();
  await page.getByRole('button', { name: 'Clear filter' }).click();
  await expect(page.getByLabel('Member ID or code')).toHaveValue('');

  await page.unroute(/\/api\/cases\?/);
  await page.route(/\/api\/cases\?/, (r) => r.fulfill(problem(500, 'boom')));
  await page.reload();
  await expect(page.getByRole('alert')).toContainText("The worklist didn't load.");
  await page.unroute(/\/api\/cases\?/);
  await page.getByRole('button', { name: 'Try again' }).click();
  await expect(page.locator('tbody tr[data-row]').first()).toContainText('M-482913');
});

test('new request: validates, creates and opens the case', async ({ page }) => {
  await page.goto('/');
  await expect(page.locator('tbody tr[data-row]').first()).toBeVisible();
  await page.locator('body').press('n');
  const dlg = page.getByRole('dialog', { name: 'New request' });
  await expect(dlg).toBeVisible();
  await expect(dlg.getByRole('option', { name: 'Lumbar spine MRI' })).toBeAttached();
  await expectNoSeriousA11y(page, 'new request modal');

  await dlg.getByRole('button', { name: 'Create request' }).click();
  await expect(dlg.getByText('Enter a member ID like M-482913.')).toBeVisible();
  await expect(dlg.getByText('Paste a clinical note.')).toBeVisible();

  await dlg.getByLabel('Member ID').fill('M-482913');
  await dlg.getByLabel('Age').fill('57');
  await dlg.getByLabel('Urgency').selectOption('expedited');
  await dlg.getByLabel('CPT codes').fill('72148');
  await dlg.getByLabel('ICD-10 codes').fill('m54.16');
  await dlg.getByLabel('Clinical note').fill('Low back pain with left leg radicular symptoms for 8 weeks.');
  const post = page.waitForRequest((r) => r.url().endsWith('/api/cases') && r.method() === 'POST');
  await dlg.getByLabel('Clinical note').press('Control+Enter');
  const body = (await post).postDataJSON();
  expect(body).toMatchObject({
    member_id: 'M-482913',
    age: 57,
    sex: 'F',
    urgency: 'expedited',
    cpt_codes: ['72148'],
    icd10_codes: ['M54.16'],
    policy_id: null,
    documents: [{ kind: 'progress_note', text: 'Low back pain with left leg radicular symptoms for 8 weeks.' }],
  });
  await expect(page).toHaveURL(/\/cases\/1042$/);
  await expect(page.getByTestId('toast').filter({ hasText: 'Request created' })).toBeVisible();
});
