import { test, expect } from '@playwright/test';
import { asTeacher, expectNoSeriousA11y, json, withSession } from './helpers';

const WS = { id: 3, code: 'distributive', name: 'Distributive property', position: 3 };
const EQ = { text: '3(x-2)=2x+7', display: '3(x − 2) = 2x + 7' };
function card(id: number, name: string, flag: 'none' | 'struggling' | 'idle', errors = 0, idle = 20) {
  return { student: { id, name }, simulated: true, workspace: WS, problem_id: 700 + id, equation: EQ, solved: false, steps: 4, errors, flag, idle_seconds: idle, last_event_at: '2026-12-10T09:29:46Z' };
}
const LIVE = {
  class: { id: 1, name: 'Period 2', student_count: 25 },
  generated_at: '2026-12-10T09:30:00Z',
  active_window_seconds: 1800,
  idle_after_seconds: 120,
  counts: { all: 3, struggling: 1, idle: 1 },
  cards: [card(31, 'Dana Whitfield', 'struggling', 3), card(32, 'Eli Park', 'idle', 0, 150), card(33, 'Ana Ruiz', 'none', 1)],
};

test.beforeEach(async ({ page, context }) => {
  await withSession(context);
  await asTeacher(page);
});

test('class live: cards, flag filter by keys, card opens the step log drawer', async ({ page }) => {
  await page.route('**/api/classes/*/live', (r) => r.fulfill(json(LIVE)));
  await page.goto('/class');
  const grid = page.getByRole('list', { name: 'Students working now' });
  await expect(grid.getByRole('button')).toHaveCount(3);
  await expect(grid.getByRole('button', { name: /^Dana Whitfield\W+Struggling.*Errors 3$/ })).toBeVisible();
  await expect(grid.getByRole('button', { name: /^Eli Park\W+Idle 2 min/ })).toContainText('Idle 2 min');

  await page.keyboard.press('2');
  await expect(page.getByRole('radio', { name: 'Struggling 1' })).toHaveAttribute('aria-checked', 'true');
  await expect(grid.getByRole('button')).toHaveCount(1);
  await page.keyboard.press('3');
  await expect(grid.getByRole('button')).toHaveText(/Eli Park/);
  await page.keyboard.press('1');
  await expect(grid.getByRole('button')).toHaveCount(3);

  // Arrow keys move between cards; Enter opens the drawer; Esc returns focus.
  const first = grid.getByRole('button').first();
  await first.focus();
  await page.keyboard.press('ArrowRight');
  const second = grid.getByRole('button').nth(1);
  await expect(second).toBeFocused();
  await page.keyboard.press('ArrowLeft');
  await expect(first).toBeFocused();
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: 'Dana Whitfield, Distributive property' });
  await expect(drawer).toBeVisible();
  await expect(drawer.getByRole('table')).toContainText('Not accepted');
  await expect(drawer.getByRole('table')).toContainText('Line above is true only at x = 13; yours is true only at x = 9.');
  await expectNoSeriousA11y(page, 'class live drawer');
  await page.keyboard.press('Escape');
  await expect(drawer).toBeHidden();
  await expect(first).toBeFocused();
});

test('class live polls about every 3 s and the simulator toggles', async ({ page }) => {
  let polls = 0;
  await page.route('**/api/classes/*/live', (r) => {
    polls++;
    return r.fulfill(json(LIVE));
  });
  await page.goto('/class');
  await expect(page.getByRole('list', { name: 'Students working now' })).toBeVisible();
  await expect.poll(() => polls, { timeout: 8000 }).toBeGreaterThanOrEqual(2);

  const put = page.waitForRequest((r) => r.url().endsWith('/api/classes/1/simulator') && r.method() === 'PUT');
  await page.getByRole('button', { name: 'Start simulator' }).click();
  expect((await put).postDataJSON()).toEqual({ running: true });
  await expect(page.getByTestId('toast').filter({ hasText: 'Simulator started.' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Stop simulator' })).toBeVisible();
});

test('class live empty and filter-empty states', async ({ page }) => {
  let live = { ...LIVE, counts: { all: 0, struggling: 0, idle: 0 }, cards: [] as unknown[] };
  await page.route('**/api/classes/*/live', (r) => r.fulfill(json(live)));
  await page.goto('/class');
  await expect(page.getByRole('heading', { name: 'Nobody is working right now' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Start simulator' })).toHaveCount(2);

  live = { ...LIVE, counts: { all: 1, struggling: 0, idle: 0 }, cards: [card(33, 'Ana Ruiz', 'none')] };
  await page.reload();
  await page.getByRole('radio', { name: 'Struggling 0' }).click();
  await expect(page.getByRole('heading', { name: 'No students match' })).toBeVisible();
  await page.getByRole('button', { name: 'Show all students' }).click();
  await expect(page.getByRole('radio', { name: 'All 1' })).toHaveAttribute('aria-checked', 'true');
});

test('class live first-load error offers Try again', async ({ page }) => {
  await page.route('**/api/classes/*/live', (r) => r.abort('failed'));
  await page.goto('/class');
  await expect(page.getByRole('alert')).toContainText('Class view did not load');
  await page.unroute('**/api/classes/*/live');
  await page.getByRole('button', { name: 'Try again' }).click();
  await expect(page.getByRole('list', { name: 'Students working now' })).toBeVisible();
});
