import { test, expect, type Page } from '@playwright/test';
import { expectNoSeriousA11y, problem, withSession } from './helpers';

// The Ride is driven deterministically through ?e2e=1 (fixed timestep, window.__gatecrash).
type GameState = {
  status: string;
  phase?: string;
  seq?: number;
  lane?: number;
  remaining_m?: number;
  sends?: number;
  health?: number;
  score?: number;
};
const state = (page: Page) => page.evaluate(() => (window as unknown as { __gatecrash: { state(): GameState } }).__gatecrash.state());
const advance = (page: Page, ms: number) => page.evaluate((m) => (window as unknown as { __gatecrash: { advance(ms: number): void } }).__gatecrash.advance(m), ms);

/** Advance game time in 100 ms steps until the phase matches (answers resolve between steps). */
async function until(page: Page, phase: string, maxMs = 20_000) {
  for (let t = 0; t < maxMs; t += 100) {
    if ((await state(page)).phase === phase) return;
    await advance(page, 100);
  }
  throw new Error(`phase ${phase} not reached`);
}

async function ready(page: Page) {
  await page.waitForFunction(() => (window as unknown as { __gatecrash?: { state(): GameState } }).__gatecrash?.state().status === 'ready', null, { timeout: 20_000 });
}

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('garage -> ride -> commit -> timeout -> quit -> results', async ({ page }) => {
  test.setTimeout(60_000);
  // Garage: pick bank + pips, start
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: 'Garage' })).toBeVisible();
  await expect(page.getByRole('radio', { name: /Web & Systems Engineering/ })).toHaveAttribute('aria-checked', 'true');
  await page.getByRole('radio', { name: '3 pips' }).click();
  await page.getByRole('button', { name: /Start ride/ }).click();
  await expect(page).toHaveURL(/\/ride\/1\?pips=3$/);
  await expect(page.getByRole('heading', { level: 1, name: /Ride/ })).toBeAttached();

  // Same ride URL in deterministic mode
  await page.goto('/ride/1?pips=3&e2e=1');
  await ready(page);
  expect((await state(page)).phase).toBe('countdown');
  await advance(page, 2200);
  expect((await state(page)).phase).toBe('approach');
  await expect(page.getByRole('region', { name: 'Question 1' })).toContainText('Which HTTP status code');
  const gates = page.getByRole('list', { name: 'Gates' });
  await expect(gates.getByRole('listitem')).toHaveCount(4);

  // lane change: 1-4 and arrows; mirror + live region follow
  await page.keyboard.press('ArrowRight');
  await expect(gates.locator('[aria-current="true"]')).toContainText('Lane C: 500');
  await expect(page.getByTestId('live-polite')).toContainText('Lane C.');
  await page.keyboard.press('2');
  await expect(gates.locator('[aria-current="true"]')).toContainText('Lane B: 404');

  // commit (boost): answer is sent at the moment of commit
  await advance(page, 1000);
  const commitReq = page.waitForRequest((r) => r.url().includes('/answers') && r.method() === 'POST');
  await page.keyboard.press('Space');
  const body = (await commitReq).postDataJSON();
  expect(body).toMatchObject({ presentation_id: 901, lane: 1, commit: 'boost' });
  expect(body.response_ms).toBeGreaterThanOrEqual(900);
  expect(body.response_ms).toBeLessThanOrEqual(1100);
  await until(page, 'straight');
  await expect(page.getByText('Correct. 404 means Not Found.')).toBeVisible();
  await expect(page.getByTestId('live-polite')).toContainText('Correct. Streak 1.');
  await expect(page.getByText('Score 130')).toBeAttached();

  // next question arrives in the answer response; straight, then approach
  await advance(page, 2600);
  const s2 = await state(page);
  expect(s2.phase).toBe('approach');
  expect(s2.seq).toBe(2);
  await expect(page.getByRole('region', { name: 'Question 2' })).toContainText('Which SQL clause');

  // timeout: the current lane counts; the API says it was wrong this time
  await page.keyboard.press('3');
  await page.route('**/api/rides/43/answers', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        replayed: false,
        outcome: { presentation_id: 902, seq: 2, lane: 2, commit: 'timeout', correct: false, correct_lane: 1, points: 0, early_bonus: 0, explanation: 'HAVING filters groups.' },
        ride: { id: 43, bank_id: 1, bank_name: 'Web & Systems Engineering', status: 'active', end_reason: null, pips: 3, health: 2, score: 130, streak: 0, best_streak: 1, gates: 2, correct_count: 1, accuracy: 0.5, theta: 0.2, se: 0.7, rating: 1040, rating_pm: 140, started_at: '2026-11-27T09:40:00Z', ended_at: null },
        next: { id: 903, seq: 3, stem: 'Which data structure is first in, first out?', options: ['Stack', 'Queue', 'Heap', 'Trie'], topic: 'Algorithms', difficulty_label: 'hard', speed_limit_kmh: 60, gate_distance_m: 300 },
      }),
    }),
  );
  const timeoutReq = page.waitForRequest((r) => r.url().includes('/answers') && r.method() === 'POST');
  await advance(page, 11_000); // 284 m at 90 km/h = 11.36 s
  expect((await state(page)).phase).toBe('approach');
  await advance(page, 600);
  const tb = (await timeoutReq).postDataJSON();
  expect(tb).toMatchObject({ presentation_id: 902, lane: 2, commit: 'timeout' });
  expect(tb.response_ms).toBeGreaterThanOrEqual(11_300);
  await expect.poll(async () => (await state(page)).health).toBe(2);
  await advance(page, 100);
  await expect(page.getByText("Time's up: lane C counted. Not quite. The answer was B: HAVING. HAVING filters groups.")).toBeVisible();
  await expect(page.getByRole('img', { name: 'Health 2 of 3' })).toBeVisible();
  await expect(page.getByTestId('live-polite')).toContainText('2 of 3 health left');

  // pause menu -> End ride -> confirm -> game over card -> results
  await page.keyboard.press('Escape');
  const paused = page.getByRole('dialog', { name: 'Paused' });
  await expect(paused).toBeVisible();
  await expect(paused.getByRole('button', { name: /Resume/ })).toBeFocused();
  await expectNoSeriousA11y(page, 'pause menu');
  expect((await state(page)).phase).toBe('straight');
  await paused.getByRole('button', { name: 'End ride' }).click();
  const confirm = page.getByRole('dialog', { name: 'End this ride?' });
  await expect(confirm).toContainText('You keep your results so far.');
  const quit = page.waitForResponse((r) => r.url().endsWith('/api/rides/43/quit'));
  await confirm.getByRole('button', { name: 'End ride' }).click();
  expect((await quit).status()).toBe(200);
  await advance(page, 800);
  const over = page.getByRole('dialog', { name: 'Ride ended' });
  await expect(over).toBeVisible();
  await expect(page.getByTestId('live-assertive')).toContainText('Game over');
  await expect(over.getByRole('button', { name: /See results/ })).toBeFocused();
  await expectNoSeriousA11y(page, 'game over');
  await over.getByRole('button', { name: /See results/ }).click();
  await expect(page).toHaveURL(/\/rides\/\d+$/); // the mock quit example returns ride 42
  await expect(page.getByRole('heading', { level: 1, name: 'Ride results' })).toBeVisible();
  await expect(page.getByRole('table', { name: 'Gate by gate' })).toContainText('Which HTTP status code');
  await expect(page.getByRole('img', { name: /Rating by gate/ })).toBeVisible();
});

test('health 0 ends the ride with "Ride over"; R rides again', async ({ page }) => {
  await page.route('**/api/rides/43/answers', (route) =>
    route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({
        replayed: false,
        outcome: { presentation_id: 901, seq: 1, lane: 1, commit: 'boost', correct: false, correct_lane: 0, points: 0, early_bonus: 0, explanation: null },
        ride: { id: 43, bank_id: 1, bank_name: 'Web & Systems Engineering', status: 'ended', end_reason: 'health', pips: 1, health: 0, score: 0, streak: 0, best_streak: 0, gates: 1, correct_count: 0, accuracy: 0, theta: -0.6, se: 0.8, rating: 880, rating_pm: 160, started_at: '2026-11-27T09:40:00Z', ended_at: '2026-11-27T09:41:00Z' },
        next: null,
      }),
    }),
  );
  await page.goto('/ride/1?pips=1&e2e=1');
  await ready(page);
  await advance(page, 2200);
  await page.keyboard.press('ArrowUp');
  await advance(page, 9000);
  await advance(page, 800);
  const over = page.getByRole('dialog', { name: 'Ride over' });
  await expect(over).toBeVisible();
  await expect(over).toContainText('Rating 880 (± 160)');
  await expect(page.getByTestId('live-polite')).toContainText('Not quite. Answer was lane A, 401. 0 of 1 health left.');
  const again = page.waitForRequest((r) => r.url().endsWith('/api/rides') && r.method() === 'POST');
  await page.keyboard.press('r');
  expect((await again).postDataJSON()).toEqual({ bank_id: 1, pips: 1 });
  await ready(page);
  expect((await state(page)).phase).toBe('countdown');
});

test('reduced motion toggle in the pause menu persists', async ({ page }) => {
  await page.goto('/ride/1?e2e=1');
  await ready(page);
  await advance(page, 2200);
  await page.keyboard.press('p');
  const dlg = page.getByRole('dialog', { name: 'Paused' });
  await dlg.getByRole('radio', { name: 'On' }).click();
  await expect(dlg.getByRole('radio', { name: 'On' })).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();
  expect(await page.evaluate(() => localStorage.getItem('gatecrash.reducedMotion'))).toBe('on');
});

test('bank too small and WebGL unavailable show their states', async ({ page }) => {
  await page.route('**/api/rides', (route) =>
    route.fulfill({ ...problem(409, 'Banks need at least 4 questions.'), body: JSON.stringify({ type: 'https://example.com/problems/bank-too-small', title: 'Conflict', status: 409, detail: 'too small' }) }),
  );
  await page.goto('/ride/1?e2e=1');
  await expect(page.getByRole('heading', { name: 'This bank is too small to ride' })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Open bank' })).toHaveAttribute('href', '/banks/1');

  await page.addInitScript(() => {
    const orig = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = function (this: HTMLCanvasElement, id: string, ...rest: unknown[]) {
      if (id.startsWith('webgl')) return null;
      return (orig as (...a: unknown[]) => unknown).call(this, id, ...rest);
    } as typeof orig;
  });
  await page.goto('/ride/1?e2e=1');
  await expect(page.getByRole('heading', { name: "3D isn't available on this device" })).toBeVisible();
  await expectNoSeriousA11y(page, 'no webgl');
  await page.getByRole('link', { name: 'Back to Garage' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Garage' })).toBeVisible();
});
