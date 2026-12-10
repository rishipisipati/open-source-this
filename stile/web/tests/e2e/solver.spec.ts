import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, json, withSession } from './helpers';

const SKILL = { id: 4, code: 'distribute', name: 'Distribute' };

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('workspaces home: continue card, cards with read-only skill bars, opens the solver', async ({ page }) => {
  await page.goto('/workspaces');
  await expect(page.getByRole('heading', { level: 2, name: 'Continue: Distributive property' })).toBeVisible();
  const card = page.getByRole('listitem').filter({ has: page.getByRole('heading', { name: 'Distributive property', exact: true }) });
  await expect(card.getByText('In progress')).toBeVisible();
  await expect(card.getByRole('progressbar', { name: 'Distribute' })).toHaveAttribute('aria-valuetext', 'Distribute 41 percent');
  await page.getByRole('button', { name: 'Continue problem' }).click();
  await expect(page).toHaveURL(/\/solver\?w=3$/);
});

test('submit a step: live preview, rejected verdict with JIT message, announced, text kept selected', async ({ page }) => {
  let parseCalls = 0;
  page.on('request', (r) => r.url().endsWith('/api/parse') && parseCalls++);
  await page.goto('/solver');
  await expect(page).toHaveURL(/\/solver\?w=3$/);
  const steps = page.getByRole('list', { name: 'Your steps' });
  await expect(steps.getByRole('listitem')).toHaveCount(2);
  const input = page.getByLabel('Next line of your solution');
  await expect(input).toBeFocused();
  await input.pressSequentially('3x-2=2x+7', { delay: 20 });
  await expect(page.locator('#preview-line')).toContainText('3(x − 2) = 2x + 7');
  expect(parseCalls).toBeLessThan(4); // debounced, not one call per key

  const submit = page.waitForRequest((r) => r.url().includes('/api/problems/812/steps'));
  await input.press('Enter');
  expect((await submit).postDataJSON()).toEqual({ line_no: 2, text: '3x-2=2x+7' });
  const rejected = steps.locator('li[data-kind="rejected"]');
  await expect(rejected).toContainText('Not accepted');
  await expect(rejected).toContainText('Multiply 3 by both terms inside the parentheses');
  await expect(rejected).toContainText('Line above is true only at x = 13; yours is true only at x = 9.');
  await expect(page.getByRole('status').filter({ hasText: 'Line 2 not accepted.' })).toHaveCount(1);
  await expect(input).toBeFocused();
  await expect(input).toHaveValue('3x-2=2x+7');
  // Skill rail shows the change as text.
  await expect(page.getByRole('button', { name: /Distribute/ }).locator('[data-changed]')).toHaveText('−8');
  await expectNoSeriousA11y(page, 'solver rejected');

  // Esc clears, ArrowUp recalls the last submitted line.
  await input.press('Escape');
  await expect(input).toHaveValue('');
  await input.press('ArrowUp');
  await expect(input).toHaveValue('3x-2=2x+7');
});

test('accepted step, solved panel with selection reason, n starts the next problem', async ({ page }) => {
  await page.route('**/api/problems/812/steps', (r) =>
    r.fulfill(
      json({
        step: { id: 9003, line_no: 2, input: 'x=13', display: 'x = 13', verdict: 'accepted', step_kind: 'solved', step_name: 'Solved', skill: SKILL, created_at: '2026-12-10T09:15:00Z' },
        mastery: [{ skill: SKILL, before: 0.41, after: 0.44, mastered: false }],
        solved: true,
        next_line_no: 3,
        next_reason: 'Distribute is at 0.44.',
      }),
    ),
  );
  await page.goto('/solver?w=3');
  const input = page.getByLabel('Next line of your solution');
  await input.fill('x=13');
  await input.press('Enter');
  await expect(page.getByRole('list', { name: 'Your steps' })).toContainText('✓ Solved');
  await expect(page.getByText('Next: Distribute is at 0.44.', { exact: true })).toBeVisible();
  await expect(page.getByRole('status').filter({ hasText: 'Line 2 accepted: solved.' })).toHaveCount(1);
  await expect(page.getByRole('button', { name: /Distribute/ }).locator('[data-changed]')).toHaveText('+3');
  const next = page.getByRole('button', { name: /Next problem/ });
  await expect(next).toBeFocused();
  const req = page.waitForRequest((r) => r.url().endsWith('/api/workspaces/3/problems') && r.method() === 'POST');
  await page.keyboard.press('n');
  await req;
  await expect(page.getByLabel('Next line of your solution')).toBeFocused();
});

test('hints: ? asks for the next level, panel accumulates, counted flag is worded', async ({ page }) => {
  const levels: number[] = [];
  await page.route('**/api/problems/812/hints', async (r) => {
    const level = r.request().postDataJSON().level as number;
    levels.push(level);
    const text = ['Goal: get all the x terms on one side.', 'Action: subtract 2x from both sides.', 'Next line: x − 6 = 7'][level - 1];
    await r.fulfill(json({ level, of: 3, text, counted: level === 1, mastery: level === 1 ? [{ skill: SKILL, before: 0.41, after: 0.35, mastered: false }] : [] }));
  });
  await page.goto('/solver?w=3');
  const input = page.getByLabel('Next line of your solution');
  await input.press('?');
  const hints = page.getByRole('region', { name: 'Hints' });
  await expect(hints).toContainText('Hint 1 of 3');
  await expect(hints).toContainText('Goal: get all the x terms on one side.');
  await expect(hints).toContainText('Counted as a miss for Distribute.');
  await hints.getByRole('button', { name: 'Show the action' }).click();
  await expect(hints).toContainText('Action: subtract 2x from both sides.');
  await expect(hints).toContainText('Not counted: this line already had a try or a hint.');
  const bottom = page.getByRole('button', { name: /^Show the next line/ }).first();
  await expect(bottom).toHaveAttribute('title', /does not count again/);
  await input.press('h');
  await expect(hints).toContainText('Next line: x − 6 = 7');
  expect(levels).toEqual([1, 2, 3]);
  await expectNoSeriousA11y(page, 'solver hints');
});

test('skill bar opens the explain trace drawer and returns focus', async ({ page }) => {
  await page.goto('/solver?w=3');
  const bar = page.getByRole('button', { name: /Distribute 41%/ });
  await bar.click();
  const drawer = page.getByRole('dialog', { name: 'Why Distribute is at 60%' });
  await expect(drawer).toBeVisible();
  await expect(drawer.getByText('P(L|correct) = 0.2·(1 − 0.1)')).toBeVisible();
  await expect(drawer.getByRole('table')).toContainText('Correct');
  await expectNoSeriousA11y(page, 'trace drawer');
  await page.keyboard.press('Escape');
  await expect(drawer).toBeHidden();
  await expect(bar).toBeFocused();
});

test('submit failures: network toast keeps the line, parse 422 shows in the preview', async ({ page }) => {
  await page.goto('/solver?w=3');
  const input = page.getByLabel('Next line of your solution');
  await page.route('**/api/problems/812/steps', (r) => r.abort('failed'));
  await input.fill('3x-6=2x+7');
  await input.press('Enter');
  await expect(page.getByRole('alert').filter({ hasText: 'Step not checked. The server did not answer, your line is still here.' })).toBeVisible();
  await expect(input).toHaveValue('3x-6=2x+7');
  await page.unroute('**/api/problems/812/steps');
  await page.route('**/api/problems/812/steps', (r) =>
    r.fulfill({
      status: 422,
      contentType: 'application/problem+json',
      body: JSON.stringify({ type: 'https://stile.dev/problems/validation', title: 'Invalid', status: 422, errors: { text: ['Not linear at character 7. Remove the x·x or division by x.'] } }),
    }),
  );
  await input.fill('3x-6=x*x');
  await input.press('Enter');
  await expect(page.locator('#preview-line')).toContainText('Not linear at character 7. Remove the x·x or division by x.');
});

test('empty workspace shows only Start first problem', async ({ page }) => {
  await page.route('**/api/workspaces/3', (r) =>
    r.fulfill(json({ workspace: { id: 3, code: 'distributive', name: 'Distributive property', position: 3 }, status: 'not_started', skills: [], problem: null })),
  );
  await page.goto('/solver?w=3');
  await expect(page.getByRole('button', { name: 'Start first problem' })).toBeVisible();
  await expect(page.getByLabel('Next line of your solution')).toHaveCount(0);
});
