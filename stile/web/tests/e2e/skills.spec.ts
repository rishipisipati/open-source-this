import { test, expect } from '@playwright/test';
import { asTeacher, expectNoSeriousA11y, json, withSession } from './helpers';

const P = { p_l0: 0.2, p_t: 0.15, p_g: 0.2, p_s: 0.1 };
const skill = (id: number, name: string) => ({ id, code: 'distribute', name, params: P, defaults: P, updated_at: '2026-12-01T08:00:00Z' });
const row = (id: number, name: string, a: number | null, b: number | null) => ({
  student: { id, name },
  simulated: true,
  cells: [
    { skill_id: 4, p_l: a, mastered: (a ?? 0) >= 0.95 },
    { skill_id: 5, p_l: b, mastered: (b ?? 0) >= 0.95 },
  ],
});
const MASTERY = {
  class: { id: 1, name: 'Period 2', student_count: 25 },
  threshold: 0.95,
  skills: [skill(4, 'Distribute'), skill(5, 'Combine like terms')],
  students: [row(31, 'Dana Whitfield', 0.41, 0.97), row(32, 'Ana Ruiz', null, 0.6)],
  class_average: [
    { skill_id: 4, p_l: 0.41, mastered: false },
    { skill_id: 5, p_l: 0.79, mastered: false },
  ],
};

test.beforeEach(async ({ page, context }) => {
  await withSession(context);
  await asTeacher(page);
  await page.route('**/api/classes/*/mastery', (r) => r.fulfill(json(MASTERY)));
});

test('heatmap: accessible cells, sort by student, grid arrow keys, Enter opens the trace', async ({ page }) => {
  await page.goto('/skills');
  const table = page.getByRole('table', { name: 'Mastery by student and skill, P(L) from 0 to 1' });
  await expect(table.getByRole('button', { name: 'Dana Whitfield, Distribute, 0.41, in progress' })).toHaveText('.41');
  await expect(table.getByRole('button', { name: 'Dana Whitfield, Combine like terms, 0.97, mastered' })).toHaveText('.97');
  await expect(table.getByRole('button', { name: 'Ana Ruiz, Distribute, –, no data' })).toHaveText('–');

  const student = page.getByRole('columnheader', { name: 'Student' });
  await expect(student).toHaveAttribute('aria-sort', 'ascending');
  await expect(table.getByRole('rowheader').first()).toHaveText('Ana Ruiz');
  await student.getByRole('button').click();
  await expect(student).toHaveAttribute('aria-sort', 'descending');
  await expect(table.getByRole('rowheader').first()).toHaveText('Dana Whitfield');

  // Roving tabindex: one tab stop, arrows move.
  await expect(table.locator('td button[tabindex="0"]')).toHaveCount(1);
  const first = table.getByRole('button', { name: /^Dana Whitfield, Distribute/ });
  await first.focus();
  await page.keyboard.press('ArrowRight');
  await expect(table.getByRole('button', { name: /^Dana Whitfield, Combine like terms/ })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  const ana = table.getByRole('button', { name: /^Ana Ruiz, Combine like terms/ });
  await expect(ana).toBeFocused();
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: /Ana Ruiz: why Combine like terms is at/ });
  await expect(drawer).toBeVisible();
  await expectNoSeriousA11y(page, 'skills trace');
  await page.keyboard.press('Escape');
  await expect(ana).toBeFocused();
  await expect(page.getByRole('heading', { level: 2, name: 'Combine like terms' })).toBeVisible();
});

test('BKT params: validation copy, save sends values, toast, heatmap refetched', async ({ page }) => {
  let fetches = 0;
  page.on('request', (r) => r.url().includes('/mastery') && fetches++);
  await page.goto('/skills');
  await expect(page.getByRole('heading', { level: 2, name: 'Distribute' })).toBeVisible();
  const pt = page.getByLabel('P(T)');
  await pt.fill('1.4');
  await page.getByRole('button', { name: 'Save parameters' }).click();
  await expect(page.getByText('Enter a number from 0 to 1.')).toBeVisible();
  await expect(pt).toHaveAttribute('aria-invalid', 'true');
  await pt.fill('0.25');
  const before = fetches;
  const put = page.waitForRequest((r) => r.url().endsWith('/api/skills/4/params') && r.method() === 'PUT');
  await page.getByRole('button', { name: 'Save parameters' }).click();
  expect((await put).postDataJSON()).toEqual({ p_l0: 0.2, p_t: 0.25, p_g: 0.2, p_s: 0.1 });
  await expect(page.getByTestId('toast').filter({ hasText: 'Saved. Heatmap recomputed from the step log.' })).toBeVisible();
  await expect.poll(() => fetches).toBeGreaterThan(before);

  const reset = page.waitForRequest((r) => r.url().endsWith('/api/skills/4/params') && r.method() === 'PUT');
  await page.getByRole('button', { name: 'Reset to defaults' }).click();
  expect((await reset).postDataJSON()).toEqual(P);
});

test('skills report empty state points to Class live', async ({ page }) => {
  await page.unroute('**/api/classes/*/mastery');
  await page.route('**/api/classes/*/mastery', (r) => r.fulfill(json({ ...MASTERY, students: [] })));
  await page.goto('/skills');
  await expect(page.getByRole('heading', { name: 'No step data yet' })).toBeVisible();
  await page.getByRole('button', { name: 'Go to Class live' }).click();
  await expect(page).toHaveURL(/\/class$/);
});
