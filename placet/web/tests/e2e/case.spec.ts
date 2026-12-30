import { test, expect, type Page } from '@playwright/test';
import { expectNoSeriousA11y, patchJson, problem, selectInDocument, withSession } from './helpers';

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

async function openCase(page: Page) {
  await page.goto('/cases/1042');
  await expect(page.getByRole('heading', { level: 1, name: /M-482913/ })).toBeVisible();
  await expect(page.getByRole('tree', { name: 'Policy criteria' })).toBeVisible();
}
const leaf = (page: Page, name: RegExp) => page.getByRole('treeitem', { name });

test('renders header, SLA clock, highlighted spans and the API recommendation', async ({ page }) => {
  await openCase(page);
  await expect(page.getByRole('timer')).toContainText(/left/);
  await expect(page.getByText('Expedited', { exact: true })).toBeVisible();
  await expect(page.locator('mark[aria-label="Evidence for criterion 4"]')).toHaveText('Denies bowel or bladder dysfunction');
  await expect(page.getByTestId('recommendation')).toContainText('Ready to approve');
  await expect(page.getByTestId('recommendation')).toContainText('4 met');
  await expect(leaf(page, /Bowel or bladder dysfunction/)).toContainText('Negated:');
  await expect(page.getByRole('treeitem', { name: /Any one of these/ })).toContainText('met');

  // chip -> span: focusing a finding highlights its sentence
  await page.getByRole('button', { name: /Denies bowel or bladder dysfunction/ }).click();
  await expect(page.locator('mark.hl-active')).toHaveText('Denies bowel or bladder dysfunction');

  // document tabs move with arrow keys
  await page.getByRole('tab', { name: /Progress note/ }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tab', { name: /PT notes/ })).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByTestId('document')).toContainText('Visit 12 of 12');
});

test('attach evidence by selecting text and pressing a number, then undo', async ({ page }) => {
  await openCase(page);
  const text = 'Strength 5/5 in both legs';
  const full = (await page.getByTestId('document').textContent()) ?? '';
  const start = full.indexOf(text);
  await selectInDocument(page, text);
  const menu = page.getByRole('menu', { name: 'Assign to criterion' });
  await expect(menu).toBeVisible();
  await expect(menu.getByRole('menuitem')).toHaveCount(6);
  await expectNoSeriousA11y(page, 'assign menu');

  // hovering a target previews the re-evaluation without saving
  const preview = page.waitForRequest((r) => r.url().endsWith('/evaluate'));
  await menu.getByRole('menuitem', { name: /Progressive neurological/ }).hover();
  const pv = (await preview).postDataJSON();
  expect(pv.attachments).toContainEqual({ criterion_key: 'neuro-deficit', document_id: 301, start, end: start + text.length });

  const post = page.waitForRequest((r) => r.url().endsWith('/api/cases/1042/evidence') && r.method() === 'POST');
  await page.keyboard.press('3');
  expect((await post).postDataJSON()).toEqual({ criterion_key: 'neuro-deficit', document_id: 301, start, end: start + text.length });
  const toast = page.getByTestId('toast').filter({ hasText: 'Evidence added to criterion 3' });
  await expect(toast).toBeVisible();
  await expect(menu).toBeHidden();

  const del = page.waitForRequest((r) => r.url().endsWith('/api/cases/1042/evidence/9001') && r.method() === 'DELETE');
  await toast.getByRole('button', { name: 'Undo' }).click();
  await del;
});

test('keyboard select mode assigns a sentence', async ({ page }) => {
  await openCase(page);
  await page.locator('body').press('s');
  await expect(page.getByText(/Select mode/)).toBeVisible();
  await page.keyboard.press('ArrowDown');
  const post = page.waitForRequest((r) => r.url().endsWith('/evidence') && r.method() === 'POST');
  await page.keyboard.press('1');
  const body = (await post).postDataJSON();
  const full = (await page.getByTestId('document').textContent()) ?? '';
  expect(full.slice(body.start, body.end)).toBe('History: Low back pain with left leg radicular symptoms for 8 weeks.');
});

test('override with a required reason, with live preview', async ({ page }) => {
  await openCase(page);
  const x = leaf(page, /Lumbar x-ray within the last 12 months/);
  await x.click();
  await expect(x).toContainText('Recency rule');
  const preview = page.waitForRequest((r) => r.url().endsWith('/evaluate'));
  await x.getByRole('button', { name: /Mark met/ }).click();
  expect((await preview).postDataJSON().overrides).toContainEqual({ criterion_key: 'xray-12mo', status: 'met' });
  await expect(page.getByText('Preview, not saved')).toBeVisible();
  await expect(page.getByLabel('Reason for override')).toBeFocused();

  await x.getByRole('button', { name: 'Save override' }).click();
  await expect(x.getByText('Write a reason for the override.')).toBeVisible();
  await page.getByLabel('Reason for override').fill('X-ray report from October is in the referral packet.');
  const put = page.waitForRequest((r) => r.url().endsWith('/overrides/xray-12mo') && r.method() === 'PUT');
  await x.getByRole('button', { name: 'Save override' }).click();
  expect((await put).postDataJSON()).toEqual({ status: 'met', reason: 'X-ray report from October is in the referral packet.' });
  await expect(page.getByTestId('toast').filter({ hasText: 'Override saved for criterion 5' })).toBeVisible();
  await expect(page.getByText('Preview, not saved')).toBeHidden();
});

test('nurse decision: route to physician requires a note', async ({ page }) => {
  await openCase(page);
  await expect(page.getByRole('button', { name: /Deny request/ })).toHaveCount(0);
  await page.locator('body').press('r');
  const dlg = page.getByRole('dialog', { name: 'Route to physician' });
  await expect(dlg).toBeVisible();
  await expectNoSeriousA11y(page, 'route dialog');
  await dlg.getByRole('button', { name: 'Route to physician' }).click();
  await expect(dlg.getByText('Write a note for the physician.')).toBeVisible();
  await dlg.getByLabel('Note for the physician').fill('Please confirm the neuro deficit.');
  const post = page.waitForRequest((r) => r.url().endsWith('/decisions'));
  await dlg.getByRole('button', { name: 'Route to physician' }).click();
  expect((await post).postDataJSON()).toEqual({ action: 'route_to_physician', version: 7, note: 'Please confirm the neuro deficit.', rationale: null });
  await expect(page.getByTestId('toast').filter({ hasText: 'Sent to physician review' })).toBeVisible();
  await expect(page).toHaveURL(/localhost:5173\/$/);
});

test('approve with unmet criteria lists them first', async ({ page }) => {
  await openCase(page);
  await page.getByRole('button', { name: /Approve request/ }).click();
  const dlg = page.getByRole('dialog', { name: 'Approve request' });
  await expect(dlg.getByText('2 criteria are not met or not found.')).toBeVisible();
  const post = page.waitForRequest((r) => r.url().endsWith('/decisions'));
  await dlg.getByRole('button', { name: 'Approve request' }).click();
  expect((await post).postDataJSON()).toMatchObject({ action: 'approve', version: 7, note: null });
  await expect(page.getByTestId('toast').filter({ hasText: 'Request approved' })).toBeVisible();
});

test('physician deny needs a rationale and at least one unmet criterion', async ({ page }) => {
  await patchJson(page, '**/api/cases/1042', (j) => {
    j.allowed_actions = ['approve', 'deny', 'request_info'];
  });
  await openCase(page);
  await expect(page.getByRole('button', { name: /Route to physician/ })).toHaveCount(0);
  await page.locator('body').press('d');
  const dlg = page.getByRole('dialog', { name: 'Deny request' });
  await expect(dlg.getByText('The denial and rationale are recorded in the audit log.')).toBeVisible();
  await expect(dlg.getByRole('checkbox', { name: /Bowel or bladder/ })).toBeChecked();
  await dlg.getByRole('checkbox', { name: /Bowel or bladder/ }).uncheck();
  await dlg.getByRole('button', { name: 'Deny request' }).click();
  await expect(dlg.getByText('Choose at least one unmet criterion.')).toBeVisible();
  await expect(dlg.getByText('Write a rationale for the denial.')).toBeVisible();
  await dlg.getByRole('checkbox', { name: /Lumbar x-ray/ }).check();
  await dlg.getByLabel('Rationale').fill('No imaging within 12 months and no red flags.');
  const post = page.waitForRequest((r) => r.url().endsWith('/decisions'));
  await dlg.getByRole('button', { name: 'Deny request' }).click();
  expect((await post).postDataJSON()).toMatchObject({ action: 'deny', rationale: 'No imaging within 12 months and no red flags.', unmet_criterion_keys: ['xray-12mo'] });
});

test('stale version shows the conflict banner and reloads', async ({ page }) => {
  await page.route('**/api/cases/1042/decisions', (r) =>
    r.fulfill({ status: 409, contentType: 'application/problem+json', body: JSON.stringify({ type: 'https://placet.dev/problems/stale-version', title: 'Conflict', status: 409, detail: 'Someone else changed this case.' }) }),
  );
  await openCase(page);
  await page.locator('body').press('a');
  await page.getByRole('dialog', { name: 'Approve request' }).getByRole('button', { name: 'Approve request' }).click();
  await expect(page.getByRole('alert').filter({ hasText: 'Someone else changed this case. Reload to see their changes.' })).toBeVisible();
  const reload = page.waitForRequest((r) => r.url().endsWith('/api/cases/1042') && r.method() === 'GET');
  await page.getByRole('button', { name: 'Reload case' }).click();
  await reload;
  await expect(page.locator('[data-state="conflict"]')).toBeHidden();
});

test('decided case is read-only', async ({ page }) => {
  await patchJson(page, '**/api/cases/1042', (j) => {
    j.status = 'approved';
    j.editable = false;
    j.allowed_actions = [];
    j.sla = { due_at: '2027-01-01T19:00:00Z', state: 'met' };
    j.decisions = [{ id: 1, action: 'approve', note: null, rationale: null, unmet_criterion_keys: [], by: { id: 3, name: 'K. Imani', role: 'physician' }, at: '2026-12-30T14:00:00Z' }];
  });
  await openCase(page);
  await expect(page.getByText('Approved by K. Imani, Dec 30, 2026, 14:00')).toBeVisible();
  await expect(page.getByRole('timer')).toHaveText(/Met deadline/);
  await expect(page.getByRole('button', { name: /Mark met|Mark not met|Approve request|Remove evidence/ })).toHaveCount(0);
  await selectInDocument(page, 'Strength 5/5');
  await expect(page.getByRole('menu', { name: 'Assign to criterion' })).toHaveCount(0);
});

test('not found and load error states', async ({ page }) => {
  await page.route('**/api/cases/77', (r) => r.fulfill(problem(404, 'Case 77 does not exist.')));
  await page.goto('/cases/77');
  await expect(page.getByText('No case with this ID.')).toBeVisible();
  await page.getByRole('link', { name: 'Back to worklist' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Worklist' })).toBeVisible();

  await page.route('**/api/cases/78', (r) => r.fulfill(problem(500, 'boom')));
  await page.goto('/cases/78');
  await expect(page.getByRole('alert')).toContainText("This case didn't load.");
});
