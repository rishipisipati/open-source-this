import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, problem, withSession } from './helpers';
import { advance, json, noEvents, outcome, pres, ready, ride, state, until } from './fixtures';

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('garage -> ride -> commit -> timeout -> quit -> results', async ({ page }) => {
  test.setTimeout(60_000);
  // Garage: pick bank + pips, start (Classic)
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: 'Garage' })).toBeVisible();
  await page.getByRole('radio', { name: 'Classic' }).click();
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
  const s1 = await state(page);
  expect(s1.phase).toBe('approach');
  // gates at true distance; answer text only on the gate panels; lane strip mirrors the answers
  expect(Math.abs((s1.gate_ahead_m ?? 0) - (s1.remaining_m ?? 0))).toBeLessThan(0.5);
  expect(s1.gate_labels).toEqual(['401', '404', '500', '302']);
  expect(s1.strip).toBe(true);
  const strip = page.getByTestId('lane-strip');
  await expect(strip).toHaveAttribute('aria-hidden', 'true');
  await expect(strip.locator('[data-lane]')).toHaveText(['1 401', '2 404', '3 500', '4 302']);
  await expect(page.getByRole('region', { name: 'Question 1' })).toContainText('Which HTTP status code');
  const gates = page.getByRole('list', { name: 'Gates' });
  await expect(gates.getByRole('listitem')).toHaveCount(4);

  // lane change: 1-4 and arrows; mirror, strip and live region follow
  await page.keyboard.press('ArrowRight');
  await expect(gates.locator('[aria-current="true"]')).toContainText('Lane 3: 500');
  await expect(page.getByTestId('live-polite')).toContainText('Lane 3.');
  await page.keyboard.press('2');
  await expect(gates.locator('[aria-current="true"]')).toContainText('Lane 2: 404');
  await strip.locator('[data-lane="0"]').click();
  expect((await state(page)).lane).toBe(0);
  await page.keyboard.press('2');

  // commit (blitz): answer sent at the moment of commit, bike reaches the gate in ~1 s
  await advance(page, 1000);
  const commitReq = page.waitForRequest((r) => r.url().includes('/answers') && r.method() === 'POST');
  await page.keyboard.press('Space');
  const body = (await commitReq).postDataJSON();
  expect(body).toMatchObject({ presentation_id: 901, lane: 1, commit: 'boost' });
  expect(body.response_ms).toBeGreaterThanOrEqual(900);
  expect(body.response_ms).toBeLessThanOrEqual(1100);
  expect(body.paused_ms).toBeGreaterThanOrEqual(1000); // countdown beyond the 1 s server lead
  await advance(page, 1000);
  await until(page, 'straight');
  // correct: no banner, next question already showing
  await expect(page.getByTestId('why-banner')).toHaveCount(0);
  await expect(page.getByTestId('live-polite')).toContainText('Correct. Streak 1.');
  await expect(page.getByText('Score 130')).toBeAttached();
  await expect(page.getByRole('region', { name: 'Question 2' })).toContainText('Which SQL clause');

  // straight gap ~0.8 s, then the approach
  await advance(page, 900);
  const s2 = await state(page);
  expect(s2.phase).toBe('approach');
  expect(s2.seq).toBe(2);

  // timeout: the current lane counts; the API says it was wrong this time
  await page.keyboard.press('3');
  await page.route('**/api/rides/43/answers', (route) =>
    route.fulfill(
      json({
        replayed: false,
        outcome: outcome({ presentation_id: 902, seq: 2, lane: 2, commit: 'timeout', correct: false, correct_lane: 1, explanation: 'HAVING filters groups after aggregation; WHERE filters rows before it.' }),
        events: noEvents,
        ride: ride({ pips: 3, health: 2, score: 130, streak: 0, best_streak: 1, gates: 2, correct_count: 1, accuracy: 0.5 }),
        next: pres(903, 3, 'Which data structure is first in, first out?', ['Stack', 'Queue', 'Heap', 'Trie'], { gate_distance_m: 300, speed_limit_kmh: 60 }),
      }),
    ),
  );
  const timeoutReq = page.waitForRequest((r) => r.url().includes('/answers') && r.method() === 'POST');
  await advance(page, 11_000); // 284 m at 90 km/h = 11.36 s
  expect((await state(page)).phase).toBe('approach');
  await advance(page, 600);
  const tb = (await timeoutReq).postDataJSON();
  expect(tb).toMatchObject({ presentation_id: 902, lane: 2, commit: 'timeout', paused_ms: 0 });
  expect(tb.response_ms).toBeGreaterThanOrEqual(11_300);
  await expect.poll(async () => (await state(page)).health).toBe(2);
  await advance(page, 100);
  // wrong: full "why" text (never truncated)
  await expect(page.getByTestId('why-banner')).toHaveText("Time's up. Lane 3 counted. The answer was HAVING. HAVING filters groups after aggregation; WHERE filters rows before it.");
  await expect(page.getByRole('img', { name: 'Health 2 of 3' })).toBeVisible();
  await expect(page.getByTestId('heal-dots')).toBeVisible();
  await expect(page.getByTestId('live-polite')).toContainText('2 of 3 health left');
  // a lane key dismisses the banner
  await page.keyboard.press('1');
  await expect(page.getByTestId('why-banner')).toHaveCount(0);

  // pause menu -> End ride -> confirm -> kinder end card -> results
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
  const over = page.getByRole('dialog', { name: 'Ride ended.' });
  await expect(over).toBeVisible();
  await expect(page.getByTestId('live-polite')).toContainText('Ride over.');
  await expect(over.getByRole('button', { name: /See results/ })).toBeFocused();
  await expectNoSeriousA11y(page, 'game over');
  await over.getByRole('button', { name: /See results/ }).click();
  await expect(page).toHaveURL(/\/rides\/\d+$/); // the mock quit example returns ride 42
  await expect(page.getByRole('heading', { level: 1, name: 'Ride results' })).toBeVisible();
  await expect(page.getByRole('table', { name: 'Gate by gate' })).toContainText('Which HTTP status code');
  await expect(page.getByRole('img', { name: /Rating by gate/ })).toBeVisible();
});

test('health 0 ends the ride kindly ("Nice ride."); R rides again', async ({ page }) => {
  await page.route('**/api/rides/43/answers', (route) =>
    route.fulfill(
      json({
        replayed: false,
        outcome: outcome({ presentation_id: 901, seq: 1, lane: 1, correct: false, correct_lane: 0 }),
        events: noEvents,
        ride: ride({ status: 'ended', end_reason: 'health', pips: 1, health: 0, gates: 1, accuracy: 0, theta: -0.6, se: 0.8, rating: 880, rating_pm: 160, ended_at: '2026-11-29T09:41:00Z' }),
        next: null,
      }),
    ),
  );
  await page.goto('/ride/1?pips=1&e2e=1');
  await ready(page);
  await advance(page, 2200);
  await page.keyboard.press('ArrowUp');
  await until(page, 'over');
  const over = page.getByRole('dialog', { name: 'Nice ride.' });
  await expect(over).toBeVisible();
  await expect(over).toContainText('1 gate, 0 right. 1 questions to rematch next time.');
  await expect(over).toContainText('Rating 880 (± 160)');
  const again = page.waitForRequest((r) => r.url().endsWith('/api/rides') && r.method() === 'POST');
  await page.keyboard.press('r');
  expect((await again).postDataJSON()).toMatchObject({ bank_id: 1, pips: 1, mode: 'classic', new_course: false });
  await ready(page);
  expect((await state(page)).phase).toBe('countdown');
});

test('bank cleared (Classic): choice card, Finish quits as finished', async ({ page }) => {
  await page.route('**/api/rides/43/answers', (route) =>
    route.fulfill(
      json({
        replayed: false,
        outcome: outcome({ presentation_id: 901, seq: 1, lane: 1, correct: true, correct_lane: 1, points: 100 }),
        events: { ...noEvents, finish_line: true },
        ride: ride({ gates: 1, correct_count: 1, cleared_count: 4, target_count: 4, cleared_at: '2026-11-29T09:41:00Z' }),
        next: pres(902, 2, 'Review: which code is Not Found?', ['401', '404', '500', '302']),
      }),
    ),
  );
  await page.route('**/api/rides/43/quit', (route) => route.fulfill(json(ride({ status: 'ended', end_reason: 'finished', gates: 1, correct_count: 1 }))));
  await page.goto('/ride/1?e2e=1');
  await ready(page);
  await advance(page, 2200);
  await page.keyboard.press('Space');
  await until(page, 'cleared');
  const card = page.getByRole('dialog', { name: 'Bank cleared!' });
  await expect(card).toBeVisible();
  await expect(card.getByRole('button', { name: /Keep riding/ })).toBeFocused();
  await expectNoSeriousA11y(page, 'bank cleared');
  await page.keyboard.press('f');
  await until(page, 'over');
  await expect(page.getByRole('dialog', { name: 'Bank cleared' })).toBeVisible();
});

test('M toggles sound and persists', async ({ page }) => {
  await page.goto('/ride/1?e2e=1');
  await ready(page);
  const mute = page.getByTestId('mute');
  await expect(mute).toHaveAttribute('aria-pressed', 'false');
  await page.keyboard.press('m');
  await expect(mute).toHaveAttribute('aria-pressed', 'true');
  expect((await state(page)).muted).toBe(true);
  expect(await page.evaluate(() => localStorage.getItem('gatecrash.muted'))).toBe('1');
  await page.reload();
  await ready(page);
  expect((await state(page)).muted).toBe(true);
  await mute.click();
  expect((await state(page)).muted).toBe(false);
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
