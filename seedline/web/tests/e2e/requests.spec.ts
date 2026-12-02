import { test, expect } from './fixtures';

test('triage: approve with a, undo, reject with button', async ({ authed: page }) => {
  await page.goto('/#/requests');
  const row = page.getByRole('row', { name: /Maya Chen, @glowwithmaya, Hydra-Silk Serum 30ml, rule would auto-approve/ });
  await expect(row).toBeVisible();
  await expect(page.getByRole('complementary', { name: 'Request detail' }).getByText('followers 22,400 ≥ 20,000')).toBeVisible();

  await row.click();
  const approve = page.waitForRequest((r) => /\/requests\/9001\/decision$/.test(r.url()));
  await page.keyboard.press('a');
  expect((await approve).postDataJSON()).toEqual({ decision: 'approve' });
  const toast = page.getByText('Approved @glowwithmaya, Hydra-Silk Serum 30ml.');
  await expect(toast).toBeVisible();

  const revert = page.waitForRequest((r) => /\/requests\/9001\/decision$/.test(r.url()) && r.postDataJSON()?.decision === 'revert');
  await page.getByRole('button', { name: 'Undo' }).click();
  await revert;
  await expect(row).toBeVisible();

  const reject = page.waitForRequest((r) => /\/requests\/9001\/decision$/.test(r.url()) && r.postDataJSON()?.decision === 'reject');
  await page.getByRole('complementary', { name: 'Request detail' }).getByRole('button', { name: /^Reject/ }).click();
  await reject;
  await expect(page.getByText('Rejected @glowwithmaya, Hydra-Silk Serum 30ml.')).toBeVisible();
});

test('triage: select with x shows the bulk bar; e expands every rule', async ({ authed: page }) => {
  await page.goto('/#/requests');
  const row = page.getByRole('row', { name: /@glowwithmaya/ });
  await row.click();
  await page.keyboard.press('x');
  await expect(page.getByRole('toolbar', { name: 'Bulk actions' }).getByRole('button', { name: 'Approve 1' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('toolbar', { name: 'Bulk actions' })).toHaveCount(0);
  const explain = page.waitForRequest((r) => r.url().endsWith('/requests/9001/explanation'));
  await page.keyboard.press('e');
  await explain;
  await expect(page.getByRole('button', { name: /Hide every rule/ })).toBeVisible();
});

test('requests empty state copy', async ({ authed: page }) => {
  await page.route('**/api/v1/requests?*', (r) => r.fulfill({ json: { items: [], next_cursor: null, total: 0 } }));
  await page.goto('/#/requests');
  await expect(page.getByText('Inbox zero. No requests are waiting. New ones arrive as the simulator advances.')).toBeVisible();
});
