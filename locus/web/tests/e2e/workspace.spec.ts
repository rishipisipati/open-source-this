import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, openWorkspace, trackEvaluate, curvePixels, preferStatus, problem, withSession, GRAPH } from './helpers';

test('typing an expression evaluates (debounced, never overlapping) and the canvas draws it', async ({ page, context }) => {
  const bodies = trackEvaluate(page);
  // slow engine: requests must still never overlap
  let inflight = 0;
  let maxInflight = 0;
  await page.route('**/api/evaluate', async (route) => {
    inflight++;
    maxInflight = Math.max(maxInflight, inflight);
    await new Promise((r) => setTimeout(r, 250));
    await route.continue();
    inflight--;
  });
  await openWorkspace(page, context);
  await expect(page.getByTestId('expr-row')).toHaveCount(2);
  await expect(page.getByText('Evaluated in 4 ms')).toBeVisible();
  await expect.poll(() => curvePixels(page)).toBeGreaterThan(200);

  const before = bodies.length;
  const input = page.getByLabel('Expression 2');
  await input.click();
  await input.press('End');
  await input.press('Enter');
  const row3 = page.getByLabel('Expression 3');
  await expect(row3).toBeFocused();
  await row3.pressSequentially('y = x^2 - a', { delay: 20 });
  await expect.poll(() => bodies.some((b) => b.expressions.some((e) => e.text === 'y = x^2 - a'))).toBe(true);
  // 11 keystrokes collapse into a handful of requests, never more than one at a time
  expect(bodies.length - before).toBeLessThanOrEqual(5);
  expect(maxInflight).toBe(1);
  // the latest state wins: the final request carries the full text
  await expect.poll(() => bodies.at(-1)?.expressions.at(-1)?.text).toBe('y = x^2 - a');
  await expectNoSeriousA11y(page, 'workspace typing');
});

test('autosave PATCHes with base_revision and shows the save state', async ({ page, context }) => {
  await openWorkspace(page, context);
  const patch = page.waitForRequest((r) => r.url().endsWith(GRAPH.replace('/g/', '/api/graphs/')) && r.method() === 'PATCH');
  await page.getByLabel('Expression 2').fill('y = a cos(x)');
  const req = await patch;
  const body = req.postDataJSON();
  expect(body.base_revision).toBe(7);
  expect(body.state.expressions[1].text).toBe('y = a cos(x)');
  await expect(page.getByTestId('save-state')).toHaveText('Saved just now');
});

test('error rows show the message, hint and Tab applies the fix', async ({ page, context }) => {
  await openWorkspace(page, context);
  await page.getByLabel('Expression 2').press('End');
  await page.getByLabel('Expression 2').press('Enter');
  const row = page.getByLabel('Expression 3');
  await row.fill('y = sin(x');
  // the mock answers row 3 with a syntax error spanning [7, 8) and a fix inserting ")" at 9
  await expect(page.getByText('This bracket is never closed.')).toBeVisible();
  await expect(row).toHaveAttribute('aria-invalid', 'true');
  await row.focus();
  await row.press('Tab');
  await expect(row).toHaveValue('y = sin(x)');
});

test('slider: arrow keys change the value and play steps once per response', async ({ page, context }) => {
  const bodies = trackEvaluate(page);
  await openWorkspace(page, context);
  const slider = page.getByRole('slider', { name: 'Slider a' });
  await expect(slider).toHaveAttribute('aria-valuetext', 'a = 2');
  await slider.focus();
  await slider.press('ArrowRight');
  await expect(page.getByLabel('Expression 1')).toHaveValue('a = 2.1');
  await expect.poll(() => bodies.at(-1)?.expressions[0]?.text).toBe('a = 2.1');
  await slider.press('Shift+ArrowRight');
  await expect(page.getByLabel('Expression 1')).toHaveValue('a = 3.1');

  await expect(page.getByTestId('save-state')).toHaveText('Saved just now');
  const n = bodies.length;
  await page.getByRole('button', { name: 'Play a' }).click();
  await expect(page.getByRole('button', { name: 'Pause a' })).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(() => bodies.length - n, { timeout: 5000 }).toBeGreaterThan(4);
  const texts = new Set(bodies.slice(n).map((b) => b.expressions[0]?.text));
  expect(texts.size).toBeGreaterThan(3);
  expect(bodies[n]?.expressions[0]?.text).toBe('a = 3.2'); // starts from the shown value
  const save = page.waitForRequest((r) => r.method() === 'PATCH');
  await page.getByRole('button', { name: 'Pause a' }).click();
  // pausing commits the value to the row text, which autosaves
  const saved = (await save).postDataJSON();
  expect(saved.state.expressions[0].text).toMatch(/^a = \d/);
  expect(saved.state.expressions[0].text).not.toBe('a = 3.1');
});

test('POI popover explains the root and returns focus on Escape', async ({ page, context }) => {
  await openWorkspace(page, context);
  const dot = page.locator('button[data-kind="root"]').first();
  await expect(dot).toHaveAccessibleName(/^Root of y = a sin\(x\) at \(1\.41, 0\)$/);
  await dot.click();
  const pop = page.getByRole('dialog', { name: 'Root' });
  await expect(pop).toBeVisible();
  await expect(pop).toContainText('x ≈ 1.4142');
  await expect(pop).toContainText('Brent');
  await expect(pop).toContainText('[1, 2]');
  await expect(pop).toContainText('2.2e-16');
  await expectNoSeriousA11y(page, 'poi popover');
  await pop.getByRole('button', { name: 'Label point' }).click();
  await expect(pop.getByRole('button', { name: 'Remove label' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(pop).toBeHidden();
  await expect(dot).toBeFocused();
});

test('canvas keys pan and zoom locally, then refetch at the new viewport', async ({ page, context }) => {
  const bodies = trackEvaluate(page);
  await openWorkspace(page, context);
  const canvas = page.getByRole('application', { name: 'Graph canvas' });
  const before = JSON.parse((await page.getByTestId('graph-canvas').getAttribute('data-view')) ?? '{}');
  await canvas.focus();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('+');
  const after = JSON.parse((await page.getByTestId('graph-canvas').getAttribute('data-view')) ?? '{}');
  expect(after.xmax - after.xmin).toBeLessThan(before.xmax - before.xmin);
  await expect.poll(() => bodies.at(-1)?.viewport.xmin).not.toBe(bodies[0]?.viewport.xmin);
  await page.keyboard.press('0');
  await expect.poll(async () => JSON.parse((await page.getByTestId('graph-canvas').getAttribute('data-view')) ?? '{}').xmin).toBeCloseTo(before.xmin, 5);
  // trace mode follows the curve with the keyboard
  await page.keyboard.press('t');
  await expect(page.getByTestId('trace-tooltip')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('trace-tooltip')).toBeHidden();
});

test('Ctrl+S takes a named snapshot', async ({ page, context }) => {
  await openWorkspace(page, context);
  await page.getByLabel('Expression 2').click();
  await page.keyboard.press('Control+s');
  const dlg = page.getByRole('dialog', { name: 'Name this snapshot' });
  await expect(dlg).toBeVisible();
  await dlg.getByLabel('Snapshot name').fill('Before phase shift');
  const post = page.waitForRequest((r) => r.url().endsWith('/api/graphs/12/versions') && r.method() === 'POST');
  await dlg.getByRole('button', { name: 'Save snapshot' }).click();
  expect((await post).postDataJSON()).toEqual({ base_revision: 7, label: 'Before phase shift' });
  await expect(page.getByTestId('toast').first()).toContainText('Snapshot saved');
});

test('a stale save (409) opens the conflict dialog, then a banner; Reload refetches', async ({ page, context }) => {
  await openWorkspace(page, context);
  await preferStatus(page, '**/api/graphs/12', 409, 'PATCH');
  await page.getByLabel('Expression 2').fill('y = 3 sin(x)');
  const dlg = page.getByRole('dialog', { name: 'This graph changed elsewhere' });
  await expect(dlg).toBeVisible();
  await expect(dlg).toContainText('Reload to see the newer version, or save yours as a copy.');
  await expect(page.getByTestId('save-state')).toHaveText('Conflict');
  await expectNoSeriousA11y(page, 'conflict dialog');
  await page.keyboard.press('Escape');
  const banner = page.getByTestId('conflict-banner');
  await expect(banner).toContainText('This graph changed elsewhere');
  const reload = page.waitForRequest((r) => r.url().endsWith('/api/graphs/12') && r.method() === 'GET');
  await banner.getByRole('button', { name: 'Reload' }).click();
  await reload;
  await expect(banner).toBeHidden();
  await expect(page.getByLabel('Expression 2')).toHaveValue('y = a sin(x)');
});

test('engine failures keep the last geometry and show the right banner', async ({ page, context }) => {
  await openWorkspace(page, context);
  await page.route('**/api/evaluate', (r) => r.fulfill(problem(500, 'boom')));
  await page.getByLabel('Expression 2').fill('y = 2 sin(x)');
  await expect(page.getByTestId('eval-banner')).toContainText('Could not evaluate. Showing the last good result.');
  expect(await curvePixels(page)).toBeGreaterThan(200);
  await page.unroute('**/api/evaluate');
  await page.route('**/api/evaluate', (r) =>
    r.fulfill({ ...problem(429, 'Slow down'), headers: { 'Retry-After': '1' } }),
  );
  await page.getByTestId('eval-banner').getByRole('button', { name: 'Retry' }).click();
  await expect(page.getByTestId('eval-banner')).toContainText('Too many requests. Slow down for a few seconds.');
  await page.unroute('**/api/evaluate');
  await expect(page.getByTestId('eval-banner')).toBeHidden({ timeout: 5000 });
});

test('load failure and empty graph states', async ({ page, context }) => {
  await withSession(context);
  await preferStatus(page, '**/api/graphs/99', 404);
  await page.goto('/g/99');
  await expect(page.getByRole('heading', { level: 2, name: 'Could not open this graph' })).toBeVisible();
  await expect(page.getByText('It may have been deleted, or the server is unreachable.')).toBeVisible();
  await page.unroute('**/api/graphs/99');
  await page.route('**/api/graphs/14', (r) =>
    r.request().method() === 'GET'
      ? r.fulfill({
          json: {
            id: 14, title: 'Blank', revision: 1, share_slug: null, sample: false,
            state: { schema_version: 1, expressions: [], viewport: { xmin: -10, xmax: 10, ymin: -6.25, ymax: 6.25 }, settings: { grid: true, axis_labels: true } },
            created_at: '2026-12-04T10:00:00Z', updated_at: '2026-12-04T10:00:00Z', thumbnail_url: '/api/graphs/14/thumbnail.svg?v=1',
          },
        })
      : r.fallback(),
  );
  await page.goto('/g/14');
  await expect(page.getByText('to draw your first curve.')).toBeVisible();
  await expect(page.getByLabel('Expression 1')).toBeFocused();
});

test('command palette and share modal', async ({ page, context }) => {
  await openWorkspace(page, context);
  await page.keyboard.press('Control+k');
  const combo = page.getByRole('combobox', { name: 'Search commands' });
  await expect(combo).toBeFocused();
  await page.route('**/api/graphs?*', (r) => r.fulfill({ json: { items: [], next_cursor: null } }));
  await combo.fill('zzzz');
  await expect(page.getByText('No command matches "zzzz". Try "history" or "share".')).toBeVisible();
  await combo.fill('share');
  await expectNoSeriousA11y(page, 'palette');
  await page.keyboard.press('Enter');
  const dlg = page.getByRole('dialog', { name: 'Share this graph' });
  await expect(dlg).toBeVisible();
  const sw = dlg.getByRole('switch', { name: 'Anyone with the link can view' });
  await expect(sw).toHaveAttribute('aria-checked', 'true');
  await expect(dlg.getByLabel('Share link')).toHaveValue(/\/s\/k3Vq9TzR1mXa0bLc$/);
  await dlg.getByRole('tab', { name: 'Link' }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(dlg.getByLabel('Embed snippet')).toHaveValue(/<iframe src=".*\/embed\/k3Vq9TzR1mXa0bLc"/);
  await expectNoSeriousA11y(page, 'share modal');
});

test('share modal: assessment profile saves optimistically and reverts on error', async ({ page, context }) => {
  await openWorkspace(page, context);
  const bodies: { public: boolean; profile?: { mode: string; disabled: string[] } }[] = [];
  let fail = false;
  await page.route('**/api/graphs/12/share', async (route) => {
    const body = route.request().postDataJSON();
    bodies.push(body);
    if (fail) return route.fulfill(problem(500, 'Database unavailable.'));
    await route.fulfill({ json: { share_slug: 'k3Vq9TzR1mXa0bLc', profile: body.profile } });
  });
  await page.getByRole('button', { name: 'Share', exact: true }).click();
  const dlg = page.getByRole('dialog', { name: 'Share this graph' });
  const section = dlg.getByRole('group', { name: 'Assessment profile' });
  await expect(section).toBeVisible();
  const mode = section.getByRole('radiogroup', { name: 'Viewer mode' });
  await expect(mode.getByRole('radio', { name: 'View only' })).toHaveAttribute('aria-checked', 'true');
  // keyboard: arrows move the selection and save it
  await mode.getByRole('radio', { name: 'View only' }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(mode.getByRole('radio', { name: 'Explore' })).toHaveAttribute('aria-checked', 'true');
  await expect.poll(() => bodies.at(-1)).toEqual({ public: true, profile: { mode: 'explore', disabled: [] } });
  await section.getByRole('checkbox', { name: 'Turn off points of interest' }).check();
  await section.getByRole('checkbox', { name: 'Turn off regressions' }).check();
  // sent in the documented order, whatever the click order
  await expect.poll(() => bodies.at(-1)?.profile).toEqual({ mode: 'explore', disabled: ['regressions', 'points_of_interest'] });
  await expectNoSeriousA11y(page, 'share modal profile');
  // a failed save reverts to what the server last confirmed and says so
  fail = true;
  const tables = section.getByRole('checkbox', { name: 'Turn off tables' });
  await tables.click();
  await expect(page.getByText('Could not save the assessment profile.', { exact: false })).toBeVisible();
  await expect(tables).not.toBeChecked();
  await expect(section.getByRole('checkbox', { name: 'Turn off regressions' })).toBeChecked();
});
