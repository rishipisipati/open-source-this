import { expect, test, type Page } from '@playwright/test';
import { useRichBuilder } from '../fixtures/routes';
import * as rich from '../fixtures/rich';
import { asStaff, expectAccessible, toast } from './helpers';

test.beforeEach(async ({ context, baseURL }) => asStaff(context, baseURL!));

const count = (page: Page) => page.getByTestId('item-count');

test('builder opens the first draft and renders live evaluation from the mock', async ({ page }) => {
  await page.goto('/forms');
  await expect(page).toHaveURL(/\/forms\/3$/);
  await expect(page.getByRole('heading', { name: 'Form C', level: 1 })).toBeVisible();
  const evalPane = page.getByTestId('eval-pane');
  await expect(evalPane.getByRole('button', { name: /Projected KR-20 .*Explain/ })).toBeVisible();
  await expect(evalPane.getByRole('meter').first()).toHaveAttribute('aria-valuetext', /target, .* actual/);
  await expectAccessible(page, 'form builder (mock)');
  await evalPane.getByRole('button', { name: 'Explain KR-20' }).click();
  await expect(page.getByRole('dialog', { name: /Explain/ })).toBeVisible();
});

test('keyboard add (a), drag and drop, remove (x), undo (u), autosave and debounced evaluate', async ({ page }) => {
  await useRichBuilder(page);
  const evaluates: string[] = [];
  const patches: string[] = [];
  page.on('request', (r) => {
    if (r.url().endsWith('/api/forms/evaluate')) evaluates.push(r.postData() ?? '');
    if (r.method() === 'PATCH' && r.url().endsWith('/api/forms/3')) patches.push(r.postData() ?? '');
  });
  await page.goto('/forms/3');
  await expect(page.getByText('This form has no items')).toBeVisible();
  await expect(count(page)).toContainText('0 / 60');

  // keyboard: focus bank with [ / ] then add with a
  const bank = page.getByTestId('bank-list');
  await bank.focus();
  await page.keyboard.press('a');
  await expect(count(page)).toContainText('1 / 60');
  await expect(page.getByRole('listitem', { name: /PL-1204/ })).toBeVisible();
  // the bank row is now dimmed with a check
  await expect(page.locator('#bank-opt-1204')).toHaveAttribute('aria-disabled', 'true');

  // drag a Networking item from the bank onto the Security section: it snaps to its own domain
  const sec = page.getByRole('group', { name: 'Security & IAM' });
  await page.locator('#bank-opt-1118').dragTo(sec);
  await expect(count(page)).toContainText('2 / 60');
  await expect(page.getByRole('list', { name: 'Networking items' }).getByRole('listitem', { name: /PL-1118/ })).toBeVisible();

  // enemy refusal: PL-1107 is an enemy of nothing on this blank form, so it adds; over-exposed refuses
  await page.locator('#bank-opt-1415').dispatchEvent('click');
  await bank.focus();
  await page.keyboard.press('a');
  await expect(toast(page).filter({ hasText: /PL-1415 is over-exposed/ })).toBeVisible();
  await expect(count(page)).toContainText('2 / 60');

  // remove with x, undo with u
  await page.getByRole('listitem', { name: /PL-1204/ }).focus();
  await page.keyboard.press('x');
  await expect(count(page)).toContainText('1 / 60');
  await page.keyboard.press('u');
  await expect(count(page)).toContainText('2 / 60');

  await expect.poll(() => (evaluates.length ? JSON.parse(evaluates.at(-1)!).item_ids.length : 0)).toBe(2);
  expect(JSON.parse(evaluates.at(-1)!)).toMatchObject({ length: 60, cut_score: 42 });
  await expect.poll(() => patches.length, { timeout: 5000 }).toBeGreaterThan(0);
  expect(JSON.parse(patches.at(-1)!)).toMatchObject({ version: expect.any(Number), item_ids: expect.any(Array) });
  await expect(page.getByTestId('save-status')).toContainText(/Saved/);
  await expectAccessible(page, 'form builder (rich)');
});

test('stale evaluate requests are aborted', async ({ page }) => {
  await useRichBuilder(page);
  await page.route('**/api/forms/evaluate', async (r) => {
    await new Promise((res) => setTimeout(res, 600));
    await r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(rich.evaluation) }).catch(() => {});
  });
  const failed: string[] = [];
  page.on('requestfailed', (r) => r.url().endsWith('/api/forms/evaluate') && failed.push(r.failure()?.errorText ?? ''));
  await page.goto('/forms/3');
  await expect(page.getByTestId('eval-pane').getByText(/updated/)).toBeVisible({ timeout: 5000 });
  await page.getByTestId('bank-list').focus();
  await page.keyboard.press('a');
  await expect(page.getByTestId('eval-status')).toContainText('Evaluating');
  await page.waitForTimeout(250);
  await page.keyboard.press('a');
  await expect.poll(() => failed.length).toBeGreaterThan(0);
  await expect(page.getByTestId('eval-status')).toContainText('updated', { timeout: 5000 });
});

test('auto-fill via /forms/assemble shows a toast and per-pick reasons', async ({ page }) => {
  await useRichBuilder(page);
  await page.route('**/api/forms/assemble', (r) =>
    r.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        item_ids: [1204, 1118],
        picks: [
          { item_id: 1204, domain_id: 3, reason: 'Highest r_pb (0.41) in Security & IAM within p 0.40-0.85, no enemies' },
          { item_id: 1118, domain_id: 2, reason: 'Highest r_pb in Networking within band' },
        ],
        unfilled: [],
      }),
    }),
  );
  await page.goto('/forms/3');
  await expect(page.getByText('This form has no items')).toBeVisible();
  await page.keyboard.press('Shift+A');
  await expect(toast(page).filter({ hasText: 'Auto-fill added 2 items. Press u to undo.' })).toBeVisible();
  await expect(page.locator('[role=tooltip]').filter({ hasText: 'Highest r_pb (0.41)' })).toBeAttached();
  await page.keyboard.press('u');
  await expect(count(page)).toContainText('0 / 60');
});

test('publish is blocked by violations, then publishes when clean', async ({ page }) => {
  await useRichBuilder(page);
  await page.goto('/forms/2');
  await expect(count(page)).toContainText('60 / 60');
  const violations = page.getByTestId('violations');
  await expect(violations.getByText('PL-0310', { exact: true })).toBeVisible();
  await expect(violations.getByText('Publish is off until 1 blocking issue is resolved.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Publish form' })).toHaveAttribute('aria-disabled', 'true');
  await page.keyboard.press('Control+Shift+P');
  await expect(toast(page).filter({ hasText: /Publish is off/ })).toBeVisible();
  // clicking a violation focuses the item in the form
  await violations.getByRole('button', { name: /enemies/ }).click();
  await expect(page.getByRole('listitem', { name: /PL-0310/ })).toBeFocused();

  // now the server says the draft is clean
  await page.route('**/api/forms/evaluate', (r) =>
    r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ ...rich.evaluation, publishable: true, violations: [] }) }),
  );
  await page.route('**/api/forms/2/publish', (r) =>
    r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ ...rich.form, status: 'published', published_at: new Date().toISOString() }) }),
  );
  await page.getByLabel('Cut score').fill('43');
  await expect(page.getByRole('button', { name: 'Publish form' })).not.toHaveAttribute('aria-disabled', 'true');
  await page.getByRole('button', { name: 'Publish form' }).click();
  const modal = page.getByRole('alertdialog', { name: 'Publish Form B?' });
  await expect(modal).toContainText('Publishing locks all 60 items and the cut score of 43. A published form can never be edited.');
  await expect(modal.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await expectAccessible(page, 'publish modal');
  await modal.getByRole('button', { name: 'Publish form' }).click();
  await expect(toast(page).filter({ hasText: 'Form published. 60 items locked.' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'View results' })).toBeVisible();
});

test('evaluate failure keeps last values and offers retry', async ({ page }) => {
  await useRichBuilder(page);
  await page.goto('/forms/2');
  await expect(page.getByTestId('eval-status')).toContainText('updated');
  await page.route('**/api/forms/evaluate', (r) => r.fulfill({ status: 500, body: '{}' }));
  await page.getByLabel('Cut score').fill('40');
  await expect(page.getByText('Could not evaluate this draft. The numbers below are out of date.')).toBeVisible();
  await page.unroute('**/api/forms/evaluate');
  await useRichBuilder(page);
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(page.getByText('Could not evaluate this draft.')).toBeHidden();
});
