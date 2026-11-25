import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, withSession } from './helpers';
import { PLAYLIST, WINDOW, instances, mockRich } from './fixtures';

// Core flows against the Prism mock, with richer GET fixtures (fixtures.ts) layered on top.
test.beforeEach(async ({ page, context }) => {
  await withSession(context);
  await mockRich(page);
});

test('code a press: hotkey creates an instance via the API and announces it; label attaches to it', async ({ page }) => {
  await page.goto('/sessions/1/code');
  await expect(page.getByTestId('code-grid')).toBeVisible();
  await expect(page.locator('[data-bar]').first()).toBeAttached();
  const shot = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/api/matches/1/instances'));
  await page.keyboard.press('s');
  const body = (await shot).postDataJSON();
  expect(body).toMatchObject({ button_id: 3 });
  expect(typeof body.t_ms).toBe('number');
  await expect(page.getByRole('status').filter({ hasText: 'Shot added at' })).toBeAttached();
  // label press (hotkey 1 = Right) targets the instance the server just returned (Prism: id 101)
  const label = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/api/matches/1/instances'));
  await page.keyboard.press('1');
  expect((await label).postDataJSON()).toMatchObject({ button_id: 20, target_instance_id: 101 });
  // mouse press on a grid button works too and the help modal lists hotkeys
  const pass = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/api/matches/1/instances'));
  await page.getByTestId('code-grid').getByRole('button', { name: 'Pass', exact: true }).click();
  expect((await pass).postDataJSON()).toMatchObject({ button_id: 2 });
  await page.keyboard.press('?');
  await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeVisible();
  await expectNoSeriousA11y(page, 'shortcuts modal');
});

test('failed press shows the spec copy', async ({ page }) => {
  await page.route(/\/api\/matches\/1\/instances$/, (r) => (r.request().method() === 'POST' ? r.fulfill({ status: 500, json: { type: 'about:blank', title: 'x', status: 500 } }) : r.fallback()));
  await page.goto('/sessions/1/code');
  await expect(page.getByTestId('code-grid')).toBeVisible();
  await page.keyboard.press('s');
  await expect(page.getByTestId('toast').first()).toContainText("Couldn't save that instance. It was not added. Try again.");
});

test('J/K/L transport and frame stepping move the clock', async ({ page }) => {
  await page.goto('/sessions/1/code');
  await expect(page.getByTestId('code-grid')).toBeVisible();
  const slider = page.getByRole('slider', { name: 'Scrub' });
  await page.keyboard.press('.');
  await expect(slider).toHaveAttribute('aria-valuenow', '40');
  await page.keyboard.press('Shift+.');
  await expect(slider).toHaveAttribute('aria-valuenow', '5040');
  await page.keyboard.press('l');
  await expect(page.getByRole('button', { name: 'Pause' })).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('k');
  await expect(page.getByRole('button', { name: 'Play' })).toHaveAttribute('aria-pressed', 'false');
  const now = Number(await slider.getAttribute('aria-valuenow'));
  expect(now).toBeGreaterThan(5040);
});

test('trim: edge drag previews, PATCHes once debounced, and the server instance wins', async ({ page }) => {
  const first = instances()[0]!;
  const patches: { start_ms?: number; end_ms?: number }[] = [];
  await page.route(/\/api\/instances\/\d+$/, async (r) => {
    if (r.request().method() !== 'PATCH') return r.fallback();
    const b = r.request().postDataJSON();
    patches.push(b);
    // Server snaps the end to a whole second and says so.
    const end = Math.round(b.end_ms / 1000) * 1000;
    await r.fulfill({ json: { action: 'updated', adjusted: end !== b.end_ms, primary_id: first.id, instances: [{ ...first, start_ms: b.start_ms, end_ms: end }] } });
  });
  await page.goto('/sessions/1/code');
  const bar = page.locator(`[data-bar="${first.id}"]`);
  await bar.scrollIntoViewIfNeeded();
  const box = (await bar.boundingBox())!;
  await page.mouse.move(box.x + box.width - 2, box.y + box.height / 2);
  await page.mouse.down();
  for (let i = 1; i <= 8; i++) await page.mouse.move(box.x + box.width - 2 + i * 5, box.y + box.height / 2);
  await expect(page.getByRole('status').filter({ hasText: /\(\d+\.\d\d s\)/ })).toBeVisible(); // drag tooltip
  const grown = (await bar.boundingBox())!.width;
  expect(grown).toBeGreaterThan(box.width + 20); // optimistic preview
  await page.mouse.up();
  await expect.poll(() => patches.length).toBe(1); // debounced: one PATCH for the whole drag
  expect(patches[0]!.start_ms).toBe(first.start_ms);
  expect(patches[0]!.end_ms).toBeGreaterThan(first.end_ms);
  const serverEnd = Math.round(patches[0]!.end_ms! / 1000) * 1000;
  const mm = Math.floor(serverEnd / 60000);
  const ss = String(Math.floor((serverEnd % 60000) / 1000)).padStart(2, '0');
  await expect(bar).toHaveAttribute('aria-label', new RegExp(`to ${mm}:${ss}`));
  await expect(page.getByTestId('toast').first()).toContainText("Your changes were saved with the server's timing.");
  // keyboard trim: Shift+ArrowRight moves the end by one frame
  await bar.focus();
  await page.keyboard.press('Shift+ArrowRight');
  await expect.poll(() => patches.length).toBe(2);
  expect(patches[1]!.end_ms).toBe(serverEnd + 40);
  // Delete removes via the API and offers undo
  const del = page.waitForRequest((r) => r.method() === 'DELETE' && /\/api\/instances\/\d+$/.test(r.url()));
  await bar.focus();
  await page.keyboard.press('Delete');
  await del;
  await expect(page.getByTestId('toast').filter({ hasText: 'Instance deleted.' })).toBeVisible();
});

test('matrix cell click-through runs the sorter with that code and label', async ({ page }) => {
  await page.goto('/sessions/1/analyze');
  const cell = page.getByRole('button', { name: /^Shot, Right: 1 instances/ });
  const q = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/api/matches/1/sorter') && (r.postDataJSON()?.conditions?.length ?? 0) === 2);
  await cell.click();
  const body = (await q).postDataJSON();
  expect(body.conditions).toEqual([
    { ref: 'code', id: 3, negate: false, join: 'and' },
    { ref: 'label', id: 20, negate: false, join: 'and' },
  ]);
  await expect(page.getByTestId('sorter-words')).toHaveText('Shot AND Right AND NOT Blocked, 2nd half');
  await expect(page.getByRole('table', { name: 'Matching instances' }).locator('tbody tr[data-row]')).toHaveCount(1);
  // arrow keys move between matrix cells
  await cell.focus();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('button', { name: /^Shot, Centre:/ })).toBeFocused();
  // Save as playlist posts the result's instance ids
  const save = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/api/playlists'));
  await page.getByRole('button', { name: 'Save as playlist' }).click();
  expect((await save).postDataJSON()).toEqual({ name: 'Shot AND Right AND NOT Blocked, 2nd half', instance_ids: [140] });
  await expect(page).toHaveURL(/\/playlists\/1$/);
});

test('playlist reorder with the keyboard sends the new order; server reply is applied', async ({ page }) => {
  await page.route(/\/api\/playlists\/1\/order$/, async (r) => {
    const ids: number[] = r.request().postDataJSON().item_ids;
    const byId = new Map(PLAYLIST.items.map((i) => [i.id, i]));
    await r.fulfill({ json: { ...PLAYLIST, items: ids.map((id, position) => ({ ...byId.get(id)!, position })) } });
  });
  await page.goto('/playlists/1');
  const handle = page.getByRole('button', { name: /^Reorder Shot - Right/ });
  await handle.focus();
  await page.keyboard.press('Space');
  await expect(page.getByRole('status').filter({ hasText: 'Picked up clip 1 of 3' })).toBeAttached();
  await page.keyboard.press('ArrowDown');
  const put = page.waitForRequest((r) => r.method() === 'PUT' && r.url().endsWith('/api/playlists/1/order'));
  await page.keyboard.press('Space');
  expect((await put).postDataJSON()).toEqual({ item_ids: [11, 10, 12] });
  await expect(page.getByRole('status').filter({ hasText: 'Dropped at position 2' })).toBeAttached();
  await expect(page.getByRole('listitem').nth(0)).toContainText('Shot - Left');
  await expect(page.getByRole('listitem').nth(1)).toContainText('Shot - Right');
});

test('playlist pointer drag reorders and telestration editor saves shapes', async ({ page }) => {
  await page.goto('/playlists/1');
  const rows = page.getByRole('listitem');
  await expect(rows).toHaveCount(3);
  const h = (await page.getByRole('button', { name: /^Reorder Corner/ }).boundingBox())!;
  const top = (await rows.nth(0).boundingBox())!;
  const put = page.waitForRequest((r) => r.method() === 'PUT' && r.url().endsWith('/api/playlists/1/order'));
  await page.mouse.move(h.x + h.width / 2, h.y + h.height / 2);
  await page.mouse.down();
  await page.mouse.move(h.x + h.width / 2, top.y + 10, { steps: 5 });
  await page.mouse.up();
  expect((await put).postDataJSON()).toEqual({ item_ids: [12, 10, 11] });

  await page.getByRole('button', { name: 'Telestrate' }).first().click();
  const dlg = page.getByRole('dialog', { name: /^Telestrate/ });
  await expect(dlg).toBeVisible();
  await dlg.getByRole('radio', { name: 'Arrow' }).click();
  const svg = dlg.getByRole('img', { name: /Telestration over frame/ });
  const b = (await svg.boundingBox())!;
  await page.mouse.move(b.x + 100, b.y + 100);
  await page.mouse.down();
  await page.mouse.move(b.x + 220, b.y + 160, { steps: 4 });
  await page.mouse.up();
  await expect(dlg.getByRole('heading', { name: /Shapes \(2\)/ })).toBeVisible();
  await expectNoSeriousA11y(page, 'telestration editor');
  const patch = page.waitForRequest((r) => r.method() === 'PATCH' && /\/api\/playlist-items\/\d+$/.test(r.url()));
  await dlg.getByRole('button', { name: 'Save' }).click();
  const t = (await patch).postDataJSON().telestration;
  expect(t.shapes).toHaveLength(2);
  expect(t.shapes[1]).toMatchObject({ type: 'arrow', color: 'playhead', width: 4 });
  expect(t.show_ms).toBe(3000);
  await expect(page.getByTestId('toast').filter({ hasText: 'Telestration saved.' })).toBeVisible();
});

test('code window edit: hotkey capture flags a clash, then save sends the document with its version', async ({ page }) => {
  await page.goto('/code-windows?id=1');
  const table = page.getByTestId('buttons-table');
  await expect(table.locator('tbody tr')).toHaveCount(WINDOW.buttons.length + 5);
  const hk = page.getByRole('button', { name: /^Hotkey for Pass/ });
  await hk.focus();
  await page.keyboard.press('s');
  await expect(page.getByText('S is already used by Pass')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Save', exact: true })).toHaveAttribute('aria-disabled', 'true');
  await expect(page.getByText('1 problem')).toBeVisible();
  await hk.focus();
  await page.keyboard.press('p');
  await expect(page.getByText('S is already used by Pass')).toBeHidden();
  await page.getByLabel('Name, row 1', { exact: true }).fill('Pass forward');
  const put = page.waitForRequest((r) => r.method() === 'PUT' && r.url().endsWith('/api/code-windows/1'));
  await page.keyboard.press('Control+s');
  const body = (await put).postDataJSON();
  expect(body.version).toBe(4);
  expect(body.buttons[0]).toMatchObject({ id: 2, name: 'Pass forward', hotkey: 'P', kind: 'instance', lead_ms: 5000, lag_ms: 5000 });
  expect(body.label_groups.map((g: { name: string }) => g.name)).toEqual(['Zone', 'Outcome']);
  expect(body.label_groups[0].labels[0]).toMatchObject({ id: 20, name: 'Right', hotkey: '1' });
  await expect(page.getByTestId('toast').filter({ hasText: 'Saved' })).toBeVisible();
});
