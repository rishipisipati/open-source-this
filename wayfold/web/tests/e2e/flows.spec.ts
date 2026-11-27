import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession } from './helpers';
import { plannerFixtures, LAYOUT } from './fixtures';

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('trips -> planner: keyboard move re-evaluates the draft, then Ctrl+S saves it', async ({ page }) => {
  const { evals, saves } = await plannerFixtures(page);
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: 'Trips' })).toBeVisible();
  await page.getByRole('link', { name: /^Slow food weekend.*13 to 15 March/ }).click();
  await expect(page).toHaveURL(/\/trips\/1$/);
  await expect(page.getByRole('heading', { level: 1, name: 'Slow food weekend' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Save plan' })).toHaveAttribute('aria-disabled', 'true');
  await expect(page.getByRole('meter', { name: 'Joss satisfaction' })).toBeVisible();
  await expect(page.getByRole('list', { name: 'Conflicts' })).toContainText('Closed on arrival');

  // focus Tidehall Gallery (day 2, first) and move it to day 3 with Alt+ArrowDown
  const card = page.locator('[data-card="12"]');
  await card.focus();
  await page.keyboard.press('Alt+ArrowDown');
  await expect(page.getByTestId('announcer')).toHaveText('Moved to Day 3, position 1 of 2.');
  await expect(page.locator('[data-lane="2"] [data-card="12"]')).toBeFocused();
  await expect(page.getByTestId('unsaved')).toBeVisible();
  await expect.poll(() => evals.length).toBe(1);
  const last = evals.at(-1) as { layout: typeof LAYOUT };
  expect(last.layout.days[2]!.stops.map((s) => s.place_id)).toEqual([12, 25]);
  expect(last.layout.days[1]!.stops.map((s) => s.place_id)).toEqual([27, 26]);
  await expect(page.getByTestId('eval-status')).toHaveAttribute('data-eval', 'idle');
  await expect(page.getByTestId('eval-announcer')).toContainText('Plan checked. 2 conflicts, least happy traveler Joss');

  // reorder within the day, then remove and undo
  await page.keyboard.press('Alt+ArrowRight');
  await expect(page.getByTestId('announcer')).toHaveText('Moved to Day 3, position 2 of 2.');
  await page.keyboard.press('Delete');
  await expect(page.getByTestId('announcer')).toHaveText('Removed Tidehall Gallery from Day 3.');
  await expect(page.locator('[data-card="12"]')).toHaveCount(0);
  await page.keyboard.press('Control+z');
  await expect(page.locator('[data-lane="2"] [data-card="12"]')).toBeVisible();

  await page.keyboard.press('Control+s');
  await expect.poll(() => saves.length).toBe(1);
  const saved = saves[0] as { version: number; layout: typeof LAYOUT };
  expect(saved.version).toBe(4);
  expect(saved.layout.days[2]!.stops.map((s) => s.place_id)).toEqual([25, 12]);
  await expect(page.getByTestId('unsaved')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Save plan' })).toHaveAttribute('aria-disabled', 'true');
});

test('planner: drag a card to another day, Fold with a confirm, 409 on save offers reload', async ({ page }) => {
  const { evals } = await plannerFixtures(page, { saveStatus: 409 });
  await page.goto('/trips/1');
  const card = page.locator('[data-card="24"]');
  await expect(card).toBeVisible();
  const target = page.locator('[data-lane="2"] [data-card="25"]');
  const a = (await card.boundingBox())!;
  const b = (await target.boundingBox())!;
  await page.mouse.move(a.x + 20, a.y + 20);
  await page.mouse.down();
  await page.mouse.move(a.x + 40, a.y + 30, { steps: 3 });
  await expect(page.getByTestId('announcer')).toHaveText(/Picked up Kelp & Co Coffee\. Day 1, position 1 of 3\./);
  await page.mouse.move(b.x + b.width + 30, b.y + 20, { steps: 6 });
  await expect(page.locator('[data-drop]')).toBeVisible();
  await page.mouse.up();
  await expect(page.locator('[data-lane="2"] [data-card="24"]')).toBeVisible();
  await expect.poll(() => evals.length).toBeGreaterThan(0);

  // Fold with unsaved edits asks first
  await page.locator('body').click({ position: { x: 5, y: 700 } });
  await page.keyboard.press('f');
  const dlg = page.getByRole('dialog', { name: 'Replace your edits?' });
  await expect(dlg).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();

  await page.getByRole('button', { name: 'Save plan' }).click();
  await expect(page.getByTestId('stale')).toContainText('This trip changed elsewhere.');
  await expect(page.getByRole('button', { name: 'Reload' })).toBeVisible();
  await page.getByRole('button', { name: 'Reload' }).click();
  await expect(page.getByTestId('stale')).toHaveCount(0);
  await expect(page.locator('[data-lane="0"] [data-card="24"]')).toBeVisible();
});

test('planner: Fold loads the solver proposal as an unsaved draft (Prism mock)', async ({ page }) => {
  await page.goto('/trips/1');
  await expect(page.getByRole('heading', { level: 1, name: 'Slow food weekend' })).toBeVisible();
  const solve = page.waitForRequest((r) => r.url().endsWith('/api/trips/1/solve') && r.method() === 'POST');
  await page.getByRole('button', { name: /^Fold/ }).first().click();
  await solve;
  await expect(page.getByTestId('toast').first()).toContainText('Draft folded. Relaxed: daily budget.');
  await expect(page.getByTestId('unsaved')).toBeVisible();
});

test('discover: score breakdown popover and Add to day', async ({ page }) => {
  await page.goto('/trips/1/discover');
  await expect(page.getByRole('heading', { level: 1, name: 'Discover' })).toBeVisible();
  await expect(page.getByTestId('rank-count')).toContainText('1 place, ranked by best match');
  const pill = page.getByRole('button', { name: 'Score 92, show breakdown' });
  await pill.click();
  const pop = page.getByRole('dialog', { name: 'Why 92?' });
  await expect(pop).toContainText('Interest match');
  await expect(pop).toContainText('Distance from stay (1.2 km)');
  await expect(pop).toContainText('Score = weighted sum. No black-box model.');
  await page.keyboard.press('Escape');
  await expect(pop).toBeHidden();
  await expect(pill).toBeFocused();

  // Tidehall is on day 1 of the mock plan: the card offers a move
  await page.getByLabel('Day for Tidehall Gallery').selectOption('2');
  const evaluate = page.waitForRequest((r) => r.url().endsWith('/api/trips/1/evaluate'));
  await page.getByRole('button', { name: 'Move to day 3' }).click();
  const body = (await evaluate).postDataJSON() as { layout: { days: { stops: { place_id: number }[] }[] } };
  expect(body.layout.days[2]!.stops.map((s) => s.place_id)).toEqual([12]);
  await expect(page.getByTestId('toast').first()).toContainText('Added Tidehall Gallery to Day 3.');
  await expect(page.getByTestId('mini-summary')).toContainText('Day 3: 1 stop');

  await page.getByRole('button', { name: 'food' }).click();
  await expect(page).toHaveURL(/tag=food/);
});

test('party: interest grid keyboard change patches the member', async ({ page }) => {
  await page.goto('/trips/1/party');
  await expect(page.getByRole('heading', { level: 1, name: 'Party' })).toBeVisible();
  const cell = page.getByRole('gridcell', { name: 'Joss, art: 2 of 3' });
  await cell.click();
  await page.keyboard.press('ArrowDown');
  await expect(page.getByRole('gridcell', { name: 'Joss, history: 0 of 3' })).toBeFocused();
  const patch = page.waitForRequest((r) => /\/api\/trips\/1\/members\/1$/.test(r.url()) && r.method() === 'PATCH');
  await page.keyboard.press('3');
  await expect(page.getByRole('gridcell', { name: 'Joss, history: 3 of 3' })).toBeVisible();
  expect((await patch).postDataJSON()).toEqual({ interests: { history: 3 } });
  await expect(page.getByText('Saved', { exact: true }).first()).toBeVisible();

  // earliest start validation
  const start = page.getByLabel('Earliest start');
  await start.fill('8.30');
  await start.blur();
  await expect(page.getByText('Enter a time like 08:30')).toBeVisible();

  // remove confirm traps focus and cancels on Escape
  await page.getByRole('button', { name: 'Remove Joss' }).click();
  const dlg = page.getByRole('dialog', { name: 'Remove Joss?' });
  await expect(dlg).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();

  const save = page.waitForRequest((r) => /\/api\/trips\/1$/.test(r.url()) && r.method() === 'PATCH');
  await page.getByRole('button', { name: 'Save settings' }).click();
  expect((await save).postDataJSON()).toMatchObject({ days: 3, pace: 'balanced', daily_budget_cents: 21200 });
  await expect(page.getByTestId('toast').first()).toContainText('Settings saved');
});

test('places: sort, keyboard row opens the drawer, edit and save', async ({ page }) => {
  await page.goto('/places');
  await expect(page.getByRole('heading', { level: 1, name: 'Places' })).toBeVisible();
  const nameHeader = page.getByRole('columnheader', { name: 'Name' });
  await expect(nameHeader).toHaveAttribute('aria-sort', 'ascending');
  await nameHeader.getByRole('button').click();
  await expect(nameHeader).toHaveAttribute('aria-sort', 'descending');
  const row = page.locator('tbody tr[data-row]').first();
  await row.focus();
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: 'Tidehall Gallery' });
  await expect(drawer).toBeVisible();
  await expect(drawer.getByRole('group', { name: 'Opening hours' })).toBeVisible();
  await expectNoSeriousA11y(page, 'places drawer');
  await drawer.getByLabel('Name').fill('Tidehall Gallery Annex');
  // dirty close asks first
  await page.keyboard.press('Escape');
  const discard = page.getByRole('dialog', { name: 'Discard changes?' });
  await expect(discard).toBeVisible();
  await discard.getByRole('button', { name: 'Keep editing' }).click();
  await drawer.getByLabel('Tue closes').first().fill('09:00');
  await page.keyboard.press('Control+s');
  await expect(drawer.getByText('Close after open.')).toBeVisible();
  await drawer.getByLabel('Tue closes').first().fill('18:00');
  const patch = page.waitForRequest((r) => /\/api\/places\/12$/.test(r.url()) && r.method() === 'PATCH');
  await drawer.getByRole('button', { name: /Save place/ }).click();
  expect((await patch).postDataJSON()).toMatchObject({ name: 'Tidehall Gallery Annex', rating_tenths: 46 });
  await expect(page.getByTestId('toast').first()).toContainText('Place saved');
  await expect(drawer).toBeHidden();
  await expect(row).toBeFocused();
});

test('trips: create modal and delete confirm', async ({ page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { level: 1, name: 'Trips' })).toBeVisible();
  await page.keyboard.press('n');
  const modal = page.getByRole('dialog', { name: 'New trip' });
  await expect(modal).toBeVisible();
  await modal.getByRole('button', { name: 'Create trip' }).click();
  await expect(modal.getByText('Enter a title.')).toBeVisible();
  await modal.getByLabel('Title').fill('Harbour lights');
  const create = page.waitForRequest((r) => r.url().endsWith('/api/trips') && r.method() === 'POST');
  await modal.getByRole('button', { name: 'Create trip' }).click();
  expect((await create).postDataJSON()).toMatchObject({ title: 'Harbour lights', days: 3, pace: 'balanced', mode: 'walk', daily_budget_cents: 20000 });
  await expect(page).toHaveURL(/\/trips\/1$/);

  await page.goto('/');
  await page.getByRole('button', { name: 'More actions for Slow food weekend' }).click();
  await page.getByRole('menuitem', { name: 'Delete trip' }).click();
  const dlg = page.getByRole('dialog', { name: "Delete 'Slow food weekend'?" });
  await expect(dlg).toBeVisible();
  const del = page.waitForRequest((r) => /\/api\/trips\/1$/.test(r.url()) && r.method() === 'DELETE');
  await dlg.getByRole('button', { name: 'Delete trip' }).click();
  await del;
  await expect(page.getByTestId('toast').first()).toContainText('Deleted Slow food weekend.');
  await expect(page.getByText('No trips yet')).toBeVisible();
});

test('planner below 720px shows Map / Days tabs that move with arrow keys', async ({ page }) => {
  await page.setViewportSize({ width: 700, height: 800 });
  await plannerFixtures(page);
  await page.goto('/trips/1');
  const map = page.getByRole('tab', { name: 'Map' });
  await map.click();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tab', { name: 'Days' })).toBeFocused();
  await expect(page.getByRole('tab', { name: 'Days' })).toHaveAttribute('aria-selected', 'true');
  await expect(page.locator('[data-card="12"]')).toBeVisible();
});

test('error states: trip not found and ranking failure', async ({ page }) => {
  await page.route('**/api/trips/99', (r) => r.fulfill({ status: 404, contentType: 'application/problem+json', body: JSON.stringify({ type: 'about:blank', title: 'Not found', status: 404 }) }));
  await page.goto('/trips/99');
  await expect(page.getByRole('heading', { level: 1, name: 'Trip not found' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Back to trips' })).toBeVisible();

  await page.route('**/api/trips/1/rank*', (r) => r.fulfill({ status: 500, contentType: 'application/problem+json', body: JSON.stringify({ type: 'about:blank', title: 'Error', status: 500 }) }));
  await page.goto('/trips/1/discover');
  await expect(page.getByRole('alert').filter({ hasText: 'Places could not be ranked' })).toBeVisible();
});
