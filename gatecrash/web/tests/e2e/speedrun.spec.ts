import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, problem, withSession } from './helpers';
import { advance, course, json, noEvents, outcome, pres, ready, speedRide, state, until } from './fixtures';

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('garage: mode picker, streak + nudge, course, new course confirm, keys', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: 'Garage' })).toBeVisible();
  await expect(page.getByTestId('streak')).toContainText('6 day streak');
  await expect(page.getByTestId('streak')).toContainText('2 freezes');
  await expect(page.getByTestId('nudge')).toHaveText(/Your ghost on Web & Systems Engineering is 4 s from Gold\./);
  await page.keyboard.press('s');
  await expect(page.getByRole('radio', { name: 'Speedrun' })).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByRole('heading', { name: 'Ready to race' })).toBeVisible();
  const c = page.getByTestId('course');
  await expect(c).toContainText('Course: Whole bank (40 questions)');
  await expect(c).toContainText('Gold 3:02, 4 s away.');
  await expectNoSeriousA11y(page, 'garage speedrun');
  // New course with a PB asks first
  await page.keyboard.press('n');
  const dlg = page.getByRole('dialog', { name: 'New course?' });
  await expect(dlg).toBeVisible();
  await dlg.getByRole('button', { name: 'Keep this course' }).click();
  await expect(dlg).toBeHidden();
  await page.keyboard.press('c');
  await expect(page.getByRole('radio', { name: 'Classic' })).toHaveAttribute('aria-checked', 'true');
  await expect(page.getByRole('radio', { name: '5 pips' })).toBeVisible();
  expect(await page.evaluate(() => localStorage.getItem('gatecrash.mode'))).toBe('classic');
  await page.getByRole('radio', { name: 'Speedrun' }).click();
  await page.getByRole('button', { name: /Start speedrun/ }).click();
  await expect(page).toHaveURL(/\/ride\/1\?mode=speedrun&seed=1$/);
  await expect(page.getByRole('heading', { level: 1, name: /Speedrun/ })).toBeAttached();
  await page.goto('/');
  await page.keyboard.press('t');
  await expect(page.getByRole('heading', { level: 1, name: 'Trophy room' })).toBeVisible();
});

test('speedrun: start -> miss (+5 s) -> split -> finish -> run card', async ({ page }) => {
  test.setTimeout(60_000);
  const p1 = pres(901, 1, 'Which HTTP status code means Not Found?', ['401', '404', '500', '302']);
  const p2 = pres(902, 2, 'Which SQL clause filters groups?', ['WHERE', 'HAVING', 'ORDER BY', 'LIMIT']);
  const p3 = pres(903, 3, 'Which structure is FIFO?', ['Stack', 'Queue', 'Heap', 'Trie']);
  let startBody: unknown = null;
  await page.route('**/api/rides', (route) => {
    startBody = route.request().postDataJSON();
    return route.fulfill(json({ ride: speedRide(), presentation: p1 }, 201));
  });
  await page.route('**/api/banks/1/courses/1/ghost', (route) =>
    route.fulfill(json({ bank_id: 1, seed: 1, pb: { ride_id: 40, official_ms: 12000, split_ms: [4000, 8000, 12000], gates: [{ seq: 1, t_ms: 2500, correct: true }, { seq: 2, t_ms: 5000, correct: true }, { seq: 3, t_ms: 12000, correct: true }] } })),
  );
  const answers = [
    {
      outcome: outcome({ presentation_id: 901, seq: 1, lane: 1, correct: false, correct_lane: 0, penalty_ms: 5000, rematch: false, rematch_in: 3, explanation: '401 means Unauthorized? No: 404 is Not Found, 401 is Unauthorized.' }),
      events: noEvents,
      ride: speedRide({ gates: 1, official_ms: 6500, penalty_ms: 5000 }),
      next: p2,
    },
    {
      outcome: outcome({ presentation_id: 902, seq: 2, lane: 1, correct: true, correct_lane: 1, gate_ms: 1500 }),
      events: { ...noEvents, split: { index: 1, cleared: 1, elapsed_ms: 8000, split_ms: 8000, pb_delta_ms: -800, best: true }, fluency: 'learned' },
      ride: speedRide({ gates: 2, correct_count: 1, cleared_count: 1, official_ms: 8000, penalty_ms: 5000, split_ms: [8000] }),
      next: p3,
    },
    {
      outcome: outcome({ presentation_id: 903, seq: 3, lane: 1, correct: true, correct_lane: 1, gate_ms: 1400 }),
      events: { ...noEvents, finish_line: true },
      ride: speedRide({ status: 'ended', end_reason: 'finished', gates: 3, correct_count: 2, cleared_count: 3, cleared_at: '2026-11-29T09:41:00Z', official_ms: 11000, penalty_ms: 5000, split_ms: [8000, 9500, 11000], ended_at: '2026-11-29T09:41:00Z' }),
      next: null,
    },
  ];
  let n = 0;
  await page.route('**/api/rides/43/answers', (route) => route.fulfill(json({ replayed: false, ...answers[Math.min(n++, 2)] })));
  const summary = {
    ride: answers[2]!.ride,
    trace: [],
    topics: [],
    gates: [],
    run: {
      medal: 'gold', attempt: 4, is_pb: true, pb_before_ms: 12000, pb_delta_ms: -1000,
      splits: [
        { index: 1, cleared: 1, elapsed_ms: 8000, split_ms: 8000, pb_delta_ms: -800, best: true },
        { index: 2, cleared: 2, elapsed_ms: 9500, split_ms: 1500, pb_delta_ms: 300, best: false },
        { index: 3, cleared: 3, elapsed_ms: 11000, split_ms: 1500, pb_delta_ms: -500, best: true },
      ],
      sum_of_best_ms: 10500, next_medal: { medal: 'diamond', target_ms: 9000, gap_ms: 2000 }, newly_fluent: 2,
      fluency: { new: 0, learned: 1, fluent: 2, locked: 0 }, titles: ['comeback'],
    },
  };
  await page.route('**/api/rides/43', (route) => route.fulfill(json(summary)));

  await page.goto('/ride/1?mode=speedrun&seed=1&e2e=1');
  await ready(page);
  expect(startBody).toMatchObject({ bank_id: 1, mode: 'speedrun', seed: 1, new_course: false });
  await advance(page, 2200);
  const s = await state(page);
  expect(s).toMatchObject({ mode: 'speedrun', phase: 'approach', ghost: true, health: null, strip: true });
  await expect(page.getByTestId('run-timer')).toContainText('Cleared 0 of 3');
  await expect(page.getByRole('img', { name: /^Health/ })).toHaveCount(0);

  // miss: +5 s penalty flash, why banner with the full text
  await page.keyboard.press('Space');
  await until(page, 'straight');
  expect((await state(page)).official_ms).toBe(6500);
  await expect(page.getByTestId('penalty-chip')).toHaveText('+5 s');
  await expect(page.getByTestId('why-banner')).toContainText('The answer was 401. 401 means Unauthorized? No: 404 is Not Found, 401 is Unauthorized.');
  await expect(page.getByTestId('live-polite')).toContainText('Missed. Plus 5 seconds.');
  await advance(page, 400);
  expect((await state(page)).run_ms).toBeGreaterThanOrEqual(6500);

  // correct + split: delta chip vs PB (ahead = green ▼)
  await until(page, 'approach');
  await page.keyboard.press('Space');
  await until(page, 'straight');
  await expect(page.getByTestId('split-chip')).toHaveText('▼ -0.8 s');
  await expect(page.getByTestId('live-polite')).toContainText('Split 1 of 5: 0.8 seconds ahead of your best.');
  expect((await state(page)).split).toEqual({ index: 1, pb_delta_ms: -800 });
  await expect(page.getByTestId('why-banner')).toHaveCount(0);
  await expectNoSeriousA11y(page, 'speedrun hud');

  // finish -> run card from GET /rides/43
  await until(page, 'approach');
  await page.keyboard.press('Space');
  await until(page, 'over');
  const card = page.getByRole('dialog', { name: 'New personal best!' });
  await expect(card).toBeVisible();
  await expect(card.getByTestId('official-time')).toHaveText('0:11.0');
  await expect(card).toContainText('includes +5.0 s from 1 miss');
  await expect(card).toContainText('▼ 1.0 s new personal best');
  await expect(card).toContainText('Diamond is 2 s away.');
  await expect(card.getByRole('table', { name: 'Splits' }).locator('tbody tr')).toHaveCount(3);
  await expect(card).toContainText('Newly Fluent: 2 questions');
  await expect(card).toContainText('Comeback');
  await expect(card.getByRole('button', { name: /Run again/ })).toBeFocused();
  await expect(page.getByTestId('live-polite')).toContainText('Finished in 11 seconds. Gold medal.');
  await expectNoSeriousA11y(page, 'run card light');
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.waitForTimeout(400); // let colour transitions settle
  await expectNoSeriousA11y(page, 'run card dark');
  const download = page.waitForEvent('download');
  await card.getByRole('button', { name: 'Save image' }).click();
  expect((await download).suggestedFilename()).toBe('gatecrash-run-43.png');
  // R = run again on the same course
  const again = page.waitForRequest((r) => r.url().endsWith('/api/rides') && r.method() === 'POST');
  await page.keyboard.press('r');
  expect((await again).postDataJSON()).toMatchObject({ mode: 'speedrun', seed: 1, new_course: false });
});

test('speedrun: R restarts instantly mid-run; pause hides the question', async ({ page }) => {
  await page.route('**/api/rides', (route) => route.fulfill(json({ ride: speedRide(), presentation: pres(901, 1, 'Q one?', ['a', 'b', 'c', 'd']) }, 201)));
  await page.goto('/ride/1?mode=speedrun&e2e=1');
  await ready(page);
  await advance(page, 2600);
  await page.keyboard.press('Escape');
  await expect(page.getByText('Paused: timer stopped')).toBeVisible();
  await expect(page.getByTestId('lane-strip')).toHaveCount(0);
  await expect(page.getByTestId('live-polite')).toContainText('Paused.');
  await page.getByRole('dialog', { name: 'Paused' }).getByRole('button', { name: /Resume/ }).click();
  const restart = page.waitForRequest((r) => r.url().endsWith('/api/rides') && r.method() === 'POST');
  await page.keyboard.press('r');
  expect((await restart).postDataJSON()).toMatchObject({ mode: 'speedrun', seed: 1 });
  await ready(page);
  expect((await state(page)).phase).toBe('countdown');
});

const trophies = {
  medals: { diamond: 0, gold: 0, silver: 1, bronze: 0 },
  titles: [{ title: 'clean_run', count: 2 }],
  banks: [
    { bank_id: 1, bank_name: 'Web & Systems Engineering', item_count: 40, fluency: { new: 9, learned: 12, fluent: 15, locked: 4 }, courses: [course] },
    { bank_id: 2, bank_name: 'Algebra Basics', item_count: 24, fluency: { new: 24, learned: 0, fluent: 0, locked: 0 }, courses: [] },
  ],
};

test('trophy room: success, no-runs bank, empty and error states', async ({ page }) => {
  await page.route('**/api/trophies', (route) => route.fulfill(json(trophies)));
  await page.goto('/trophies');
  await expect(page.getByRole('heading', { level: 1, name: 'Trophy room' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Trophies', exact: true })).toHaveAttribute('aria-current', 'page');
  const s1 = page.getByRole('region', { name: 'Web & Systems Engineering' });
  await expect(s1).toContainText('Best 3:06');
  await expect(s1.getByTestId('next-medal')).toHaveText('Gold 3:02, 4 s away.');
  await expect(s1.getByRole('img', { name: 'Run times for Web & Systems Engineering: 3 attempts, from 4:10 down to 3:06, best 3:06.' })).toBeVisible();
  await expect(s1.getByRole('img', { name: '19 of 40 Fluent or better: 9 New, 12 Learned, 15 Fluent, 4 Locked in' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Algebra Basics' })).toContainText('No runs yet. Try a speedrun.');
  await expectNoSeriousA11y(page, 'trophies light');
  await page.emulateMedia({ colorScheme: 'dark' });
  await expectNoSeriousA11y(page, 'trophies dark');
  await page.keyboard.press(']');
  await expect(page.getByRole('region', { name: 'Web & Systems Engineering' })).toBeFocused();
  await page.keyboard.press(']');
  await expect(page.getByRole('region', { name: 'Algebra Basics' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/banks\/2$/);

  await page.unroute('**/api/trophies');
  await page.route('**/api/trophies', (route) => route.fulfill(json({ medals: { diamond: 0, gold: 0, silver: 0, bronze: 0 }, titles: [], banks: [] })));
  await page.goto('/trophies');
  await expect(page.getByText('No trophies yet. Finish a speedrun to earn your first medal.')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Go to Garage' })).toBeVisible();

  await page.unroute('**/api/trophies');
  await page.route('**/api/trophies', (route) => route.fulfill(problem(500, 'boom')));
  await page.goto('/trophies');
  await expect(page.getByText("Couldn't load your trophies. Check your connection and try again.")).toBeVisible();
});

test('bank detail shows a fluency stars column', async ({ page }) => {
  await page.goto('/banks/1');
  const table = page.getByRole('table', { name: /Questions in/ });
  await expect(table.getByRole('columnheader', { name: /Fluency/ })).toBeVisible();
  await expect(table.getByRole('img', { name: /of 3 stars/ }).first()).toBeVisible();
  await expect(page.getByRole('radiogroup', { name: 'Fluency' })).toBeVisible();
});
