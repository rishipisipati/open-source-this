import { expect, test } from '@playwright/test';
import { asCandidate, expectAccessible } from './helpers';

test('access code -> instructions -> item -> flag -> review -> submit', async ({ page, context, baseURL }) => {
  await page.goto('/take');
  const code = page.getByLabel('Access code', { exact: true });
  await expect(code).toBeVisible();
  await expectAccessible(page, 'player: access code');
  await code.fill('plxdemo0001');
  await expect(code).toHaveValue('PLX-DEMO-0001');
  await page.route('**/api/delivery/session', (r) =>
    r.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ exam_name: 'Certified Cloud Operations Associate', candidate_name: 'Dana Whitfield', item_count: 60, accommodation: 1.5, allowed_minutes: 90, closes_at: '2026-12-18T20:00:00Z', attempt_status: 'not_started' }),
    }),
  );
  await page.getByRole('button', { name: 'Continue' }).click();
  await expect(page.getByRole('heading', { name: 'Certified Cloud Operations Associate' })).toBeVisible();
  await expect(page.getByText('minutes (extended)')).toBeVisible();
  await expectAccessible(page, 'player: instructions');
  await asCandidate(context, baseURL!); // the real API sets pl_attempt on redeem
  await page.getByRole('button', { name: 'Start exam' }).click();

  const q = page.getByTestId('question');
  await expect(q).toBeVisible();
  await expect(page.getByLabel('Question 12 of 60')).toBeVisible();
  await expect(page.getByTestId('timer')).toHaveText(/\d+:\d\d/);
  await expect(page.locator('h1').first()).toBeFocused();
  await expectAccessible(page, 'player: item');

  const put = page.waitForRequest((r) => r.method() === 'PUT' && r.url().includes('/api/delivery/attempt/responses/12'));
  await page.keyboard.press('3');
  expect(JSON.parse((await put).postData() ?? '{}')).toEqual({ choice: 'C', flagged: true });
  await expect(q.getByLabel(/Grant storage admin/)).toBeChecked();
  await page.locator('h1').first().focus();
  await page.keyboard.press('f');
  await expect(page.getByRole('button', { name: /Flag/ })).toHaveAttribute('aria-pressed', 'false');
  await page.keyboard.press('f');
  await expect(page.getByRole('button', { name: /Flag/ })).toHaveAttribute('aria-pressed', 'true');

  await page.keyboard.press('r');
  await expect(page.getByTestId('review-summary')).toHaveText('You have answered 1 of 1. 1 is flagged. 0 are unanswered.');
  await expect(page.getByRole('button', { name: 'Question 12, answered, flagged' })).toBeVisible();
  await expectAccessible(page, 'player: review');
  await page.getByRole('button', { name: 'Submit exam' }).click();
  const modal = page.getByRole('alertdialog', { name: 'Submit your exam?' });
  await expect(modal).toContainText('You will not be able to change your answers.');
  await expect(modal.getByRole('button', { name: 'Keep reviewing' })).toBeFocused();
  await page.keyboard.press('Control+Enter');
  await expect(page.getByRole('heading', { name: 'Your exam is submitted' })).toBeVisible();
  await expect(page.getByText('Your answers have been recorded. You can close this window. Your results will come from your exam administrator.')).toBeVisible();
  await expectAccessible(page, 'player: submitted');
});

test('resume after reload goes straight to the question; save failure shows reconnecting bar', async ({ page, context, baseURL }) => {
  await asCandidate(context, baseURL!);
  await page.goto('/take');
  await expect(page.getByTestId('question')).toBeVisible();
  await page.route('**/api/delivery/attempt/responses/**', (r) => r.abort());
  await page.keyboard.press('1');
  await expect(page.getByText('Your last answer has not been saved. Reconnecting...')).toBeVisible();
  await page.unroute('**/api/delivery/attempt/responses/**');
  await expect(page.getByText('Your last answer has not been saved. Reconnecting...')).toBeHidden({ timeout: 8000 });
  await page.reload();
  await expect(page.getByTestId('question')).toBeVisible();
});

test('unknown and closed access codes show the exact copy', async ({ page }) => {
  let body = { status: 404, code: 'code-not-recognised' };
  await page.route('**/api/delivery/session', (r) =>
    r.fulfill({ status: body.status, contentType: 'application/problem+json', body: JSON.stringify({ type: '/p', title: 't', ...body }) }),
  );
  await page.goto('/take');
  await page.getByLabel('Access code', { exact: true }).fill('PLX-AAAA-BBBB');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toHaveText('That code was not recognised. Check it and try again.');
  body = { status: 409, code: 'sitting-not-open' };
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toHaveText('This sitting is not open. Contact your exam administrator.');
});
