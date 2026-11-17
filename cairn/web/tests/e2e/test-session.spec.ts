import type { Page, Route } from '@playwright/test';
import { expect, IDS, test } from './fixtures';

const TEST_URL = `/test/${IDS.sessionId}`;

/** Patch a Prism JSON response (Prism serves one static example per endpoint). */
async function patch(page: Page, glob: string, fn: (body: Record<string, unknown>, route: Route) => Record<string, unknown>, method = 'GET') {
  await page.route(glob, async (route) => {
    if (route.request().method() !== method) return route.fallback();
    const res = await route.fetch();
    const body = (await res.json()) as Record<string, unknown>;
    await route.fulfill({ response: res, json: fn(body, route) });
  });
}

test('child view: 1-4 selects, Enter submits, no score shown', async ({ authed: page }) => {
  await page.goto(TEST_URL);
  await expect(page.getByRole('heading', { level: 1, name: 'How many dots are in the ten-frame?' })).toBeVisible();
  await expect(page.getByRole('img', { name: 'Ten-frame with 7 dots' })).toBeVisible();
  await expect(page.locator('header').getByText('Question 5')).toBeVisible();
  const group = page.getByRole('radiogroup', { name: 'How many dots are in the ten-frame?' });
  await expect(group.getByRole('radio')).toHaveCount(4);
  await expect(page.getByRole('button', { name: /Next/ })).toHaveAttribute('aria-disabled', 'true');
  await expect(page.getByText(/θ|SE |Cairn Scale/)).toHaveCount(0);

  await page.keyboard.press('2');
  await expect(group.getByRole('radio').nth(1)).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('3');
  await expect(group.getByRole('radio').nth(2)).toHaveAttribute('aria-checked', 'true');
  await expect(group.getByRole('radio').nth(1)).toHaveAttribute('aria-checked', 'false');

  const req = page.waitForRequest((r) => r.url().includes('/responses') && r.method() === 'POST');
  await page.keyboard.press('Enter');
  const r = await req;
  expect(r.postDataJSON()).toEqual({ seq: 5, item_id: IDS.item, choice_index: 2 });
  expect(r.url()).not.toContain('include=trace');
  await expect(page.getByRole('heading', { level: 1, name: 'What fraction of the bar is shaded?' })).toBeVisible();
  await expect(page.getByRole('img', { name: 'Bar in 3 equal parts, 2 shaded' })).toBeVisible();
  await expect(page.locator('header').getByText('Question 10')).toBeVisible();
});

test('trace panel: t toggles, readout + chart + annotations, include=trace on submit', async ({ authed: page }) => {
  await page.goto(TEST_URL);
  await expect(page.getByRole('radiogroup')).toBeVisible();
  await page.keyboard.press('t');
  const panel = page.getByRole('complementary', { name: 'Ability trace' });
  await expect(panel).toBeVisible();
  await expect(panel.getByText('Rasch 1PL · EAP · prior N(0.00, 1)')).toBeVisible();
  await expect(panel.getByTestId('readout-theta')).toHaveText('−0.52');
  await expect(panel.getByRole('img', { name: /Ability trace chart over 1 items/ })).toBeVisible();
  await expect(panel.getByRole('list', { name: 'Step annotations' }).getByRole('listitem')).toHaveCount(1);
  await expect(panel.getByRole('button', { name: /Close ability trace/ })).toBeVisible();

  await page.keyboard.press('1');
  const req = page.waitForRequest((r) => r.url().includes('/responses'));
  await page.keyboard.press('Enter');
  expect((await req).url()).toContain('include=trace');
  // seq 9 step from the submit response is appended (newest first)
  await expect(panel.getByRole('list', { name: 'Step annotations' }).getByRole('listitem')).toHaveCount(2);
  await expect(panel.getByRole('listitem').first()).toContainText('#9');
  await expect(panel.getByTestId('readout-theta')).toHaveText('0.31');

  // live answers exist -> simulate is disabled with the spec copy
  await expect(panel.getByText('Simulation is available at the start of a new test.')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(panel).toBeHidden();
});

test('simulate: step highlights and advances, run toggles to pause, speed', async ({ authed: page }) => {
  // a fresh session: no answers yet, so simulation is allowed
  await patch(page, `**/api/v1/test-sessions/${IDS.sessionId}`, (b) => ({ ...b, answer_mode: null, items_answered: 0, next_seq: 1 }));
  await page.goto(`${TEST_URL}?sim=1`);
  const panel = page.getByRole('complementary', { name: 'Ability trace' });
  await expect(panel).toBeVisible();
  const slider = panel.getByRole('slider', { name: 'True ability' });
  await slider.fill('1.2');
  await expect(slider).toHaveAttribute('aria-valuetext', 'θ 1.2');

  const sim = page.waitForRequest((r) => r.url().includes('/simulate'));
  await page.keyboard.press('s');
  expect((await sim).postDataJSON()).toEqual({ true_theta: 1.2, mode: 'step' });
  // the server's answer (choice_index 1) is highlighted, then the next item appears
  await expect(page.getByRole('heading', { level: 1, name: '48 + 27 = ?' })).toBeVisible();
  await expect(panel.getByRole('listitem').first()).toContainText('true θ 0.50');
  await expect(page.getByText('Simulated student')).toBeVisible();

  await panel.getByRole('radio', { name: '5x' }).click();
  await panel.getByRole('button', { name: /^Run/ }).click();
  await expect(panel.getByRole('button', { name: /^Pause/ })).toBeVisible();
  await page.keyboard.press('r');
  await expect(panel.getByRole('button', { name: /^Run/ })).toBeVisible();

  const run = page.waitForRequest((r) => r.url().includes('/simulate') && r.postDataJSON().mode === 'run');
  await panel.getByRole('radio', { name: 'Instant' }).click();
  await panel.getByRole('button', { name: /^Run/ }).click();
  await run;
});

test('completion: stop banner, child done screen, result page replay', async ({ authed: page }) => {
  await patch(
    page,
    `**/api/v1/test-sessions/${IDS.sessionId}/responses*`,
    (b) => ({ ...b, status: 'completed', item: null, items_answered: 14, next_seq: 15 }),
    'POST',
  );
  await page.goto(TEST_URL);
  await expect(page.getByRole('radiogroup')).toBeVisible();
  await page.keyboard.press('t');
  await page.keyboard.press('4');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { level: 1, name: 'All done. Great work.' })).toBeVisible();
  const panel = page.getByRole('complementary', { name: 'Ability trace' });
  await expect(panel.getByText('Stopped at item 14: SE 0.29 is below 0.30.')).toBeVisible();
  await page.getByRole('button', { name: /Finish/ }).click();
  await expect(page).toHaveURL(new RegExp(`/results/${IDS.sessionId}`));
  await expect(page.getByRole('heading', { level: 1, name: 'Screening, Winter' })).toBeVisible();
  await expect(page.getByTestId('result-cs')).toHaveText('452');
  await expect(page.getByText('18th percentile')).toBeVisible();
  const scrub = page.getByRole('slider', { name: 'Replay item' });
  await scrub.focus();
  await page.keyboard.press('ArrowLeft');
  await expect(scrub).toHaveAttribute('aria-valuetext', 'Item 0 of 1');
  await expect(page.getByRole('link', { name: /Back to student/ }).first()).toBeVisible();
});

test('connection error shows the child-safe message and Retry', async ({ authed: page }) => {
  await page.goto(TEST_URL);
  await expect(page.getByRole('radiogroup')).toBeVisible();
  await page.route('**/responses*', (r) => r.abort('connectionreset'));
  await page.keyboard.press('1');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toContainText('We lost the connection. Your answers are saved. Ask your teacher for help.');
  await page.unroute('**/responses*');
  await page.keyboard.press('r');
  await expect(page.getByRole('radiogroup')).toBeVisible();
});

test('pre-start: Enter starts the test', async ({ authed: page }) => {
  await page.goto(`/test/new?student=${IDS.studentId}&kind=screening`);
  await expect(page.getByRole('heading', { name: 'Ready, Maya?' })).toBeVisible();
  const create = page.waitForRequest((r) => r.url().endsWith('/api/v1/test-sessions') && r.method() === 'POST');
  await page.keyboard.press('Enter');
  expect((await create).postDataJSON()).toEqual({ student_id: IDS.studentId, kind: 'screening' });
  await expect(page).toHaveURL(new RegExp(`/test/${IDS.sessionId}`));
  await expect(page.getByRole('radiogroup')).toBeVisible();
});
