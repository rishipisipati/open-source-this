import { test, expect, type Request } from '@playwright/test';
import { expectNoSeriousA11y, problem, withSession } from './helpers';

test.beforeEach(async ({ context }) => withSession(context));

const PX_PER_HOUR = 56;

test('drag a tray card onto a lane: live evaluate, then PATCH on drop', async ({ page }) => {
  const evals: Request[] = [];
  page.on('request', (r) => {
    if (r.url().endsWith('/api/plan/evaluate')) evals.push(r);
  });
  await page.goto('/dispatch');
  const card = page.getByTestId('tray').locator('[data-load="1042"]');
  await expect(card).toBeVisible();
  await expect(page.locator('[data-lane="T-04"]')).toContainText('Shift 05:00–17:00');
  await expectNoSeriousA11y(page, 'dispatch');

  const track = page.getByTestId('track-T-04');
  const cb = (await card.boundingBox())!;
  const tb = (await track.boundingBox())!;
  await page.mouse.move(cb.x + 10, cb.y + 10);
  await page.mouse.down();
  await page.mouse.move(cb.x + 40, cb.y + 20, { steps: 3 });
  // grab offset is 10px; aim at 09:00 (5 h after 04:00)
  const x = tb.x + 5 * PX_PER_HOUR * 1 + 10;
  await page.mouse.move(x, tb.y + 40, { steps: 10 });
  const ghost = page.getByTestId('ghost');
  await expect(ghost).toBeVisible();
  const panel = page.getByTestId('eval-panel');
  await expect(panel).toContainText('L-1042 on T-04 at 09:00');
  await expect(panel.locator('[data-chip="runout"]')).toContainText('arrives 08:39, 31 m before runout');
  await expect(panel.locator('[data-chip="ullage"]')).toContainText('fits 3,600 of 9,640 gal');
  await expect(panel.locator('[data-chip="shift"]')).toContainText('9 h 30 m of 12 h');
  await expect(panel.locator('[data-chip="landed"]')).toContainText('$2.5869/gal');
  // debounced: many pointer moves, few requests
  expect(evals.length).toBeLessThanOrEqual(3);
  expect(evals[0]!.postDataJSON()).toMatchObject({ load_id: 1042, truck_id: 4, start_at: '2026-11-23T09:00:00Z', product_id: 1, terminal_id: 2, supplier_id: 1 });

  const patch = page.waitForRequest((r) => r.url().endsWith('/api/loads/1042') && r.method() === 'PATCH');
  await page.mouse.up();
  expect((await patch).postDataJSON()).toEqual({ version: 3, truck_id: 4, start_at: '2026-11-23T09:00:00Z' });
  await expect(page.getByTestId('toast').first()).toContainText('L-1042 placed on T-04 at 09:00');
  await expect(page.getByTestId('track-T-04').locator('[data-load="1042"]')).toBeVisible();
});

test('keyboard mode: pick up, move, commit', async ({ page }) => {
  await page.goto('/dispatch');
  const card = page.getByTestId('tray').locator('[data-load="1042"]');
  await card.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('ghost')).toBeVisible();
  // starts at the first lane, at now (06:00) rounded to 15 minutes
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Shift+ArrowRight');
  await expect(page.getByTestId('eval-panel')).toContainText('at 07:30');
  await expect(page.getByTestId('live')).toContainText('Load L-1042, truck T-04, 07:30.', { timeout: 3000 });
  const patch = page.waitForRequest((r) => r.url().endsWith('/api/loads/1042') && r.method() === 'PATCH');
  await page.keyboard.press('Enter');
  expect((await patch).postDataJSON()).toEqual({ version: 3, truck_id: 4, start_at: '2026-11-23T07:30:00Z' });
  await expect(page.getByTestId('toast').first()).toContainText('placed on T-04 at 07:30');
});

test('keyboard mode: Escape cancels without saving', async ({ page }) => {
  let patched = false;
  page.on('request', (r) => {
    if (r.method() === 'PATCH') patched = true;
  });
  await page.goto('/dispatch');
  const card = page.getByTestId('tray').locator('[data-load="1042"]');
  await card.focus();
  await page.keyboard.press('Space');
  await expect(page.getByTestId('ghost')).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('ghost')).toBeHidden();
  await expect(card).toBeFocused();
  expect(patched).toBe(false);
});

test('drop before now is refused', async ({ page }) => {
  await page.goto('/dispatch');
  const card = page.getByTestId('tray').locator('[data-load="1042"]');
  const tb = (await page.getByTestId('track-T-04').boundingBox())!;
  const cb = (await card.boundingBox())!;
  await page.mouse.move(cb.x + 10, cb.y + 10);
  await page.mouse.down();
  await page.mouse.move(tb.x + 1 * PX_PER_HOUR + 10, tb.y + 40, { steps: 8 });
  await expect(page.getByText("Can't drop: Starts before now")).toBeVisible();
  await page.mouse.up();
  await expect(page.getByTestId('toast').first()).toContainText("L-1042 can't go there. Starts before now.");
});

test('PATCH conflict rolls back with an error toast', async ({ page }) => {
  await page.route('**/api/loads/1042', (r) => (r.request().method() === 'PATCH' ? r.fulfill(problem(409, 'Load was changed by someone else. Reload and try again.')) : r.fallback()));
  await page.goto('/dispatch');
  const card = page.getByTestId('tray').locator('[data-load="1042"]');
  await card.focus();
  await page.keyboard.press('Enter');
  await page.keyboard.press('Shift+ArrowRight');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert').filter({ hasText: "wasn't placed" })).toContainText('Load was changed by someone else');
  await expect(page.getByTestId('tray').locator('[data-load="1042"]')).toBeVisible();
});

test('evaluate failure still allows the drop with a warning', async ({ page }) => {
  await page.route('**/api/plan/evaluate', (r) => r.fulfill(problem(500, 'boom')));
  await page.goto('/dispatch');
  await page.getByTestId('tray').locator('[data-load="1042"]').focus();
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('eval-panel')).toContainText('Check unavailable');
  await page.keyboard.press('Shift+ArrowRight');
  await page.keyboard.press('Enter');
  await expect(page.getByTestId('toast').first()).toContainText('Placed without a check. Retry the evaluation from the load menu.');
});

test('why panel shows the arithmetic for a selected load', async ({ page }) => {
  await page.goto('/dispatch');
  await page.getByTestId('tray').locator('[data-load="1042"]').click();
  const why = page.getByRole('dialog', { name: 'Why · L-1042' });
  await expect(why).toBeVisible();
  await expect(why).toContainText('Landed cost');
  await expect(why).toContainText('$2.5869/gal');
  await expectNoSeriousA11y(page, 'dispatch why');
});

test('board error and empty tray states', async ({ page }) => {
  await page.route('**/api/dispatch/board', (r) => r.fulfill(problem(503, 'Planner is restarting.')));
  await page.goto('/dispatch');
  await expect(page.getByRole('alert')).toContainText("Couldn't load the plan. Planner is restarting.");
  await page.unroute('**/api/dispatch/board');
  await page.route('**/api/dispatch/board', async (r) => {
    const res = await r.fetch();
    const body = await res.json();
    body.unassigned = [];
    await r.fulfill({ response: res, json: body });
  });
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(page.getByText('All reorder windows are covered. No loads to place.')).toBeVisible();
  await expect(page.getByText('Drop a load here')).toBeVisible();
});
