import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, problem, withSession } from './helpers';
import { richCanvas } from './fixtures';

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('canvas: add a step, connect it, see live counts from the API', async ({ page }) => {
  await richCanvas(page);
  const sims: string[] = [];
  page.on('request', (r) => { if (r.url().endsWith('/simulate')) sims.push(r.postData() ?? ''); });
  await page.goto('/journeys/1');
  await expect(page.locator('[data-node="entry"]')).toContainText('Added to cart');
  await expect(page.getByText('4,812 entered')).toBeVisible();
  await expect(page.getByText('sent 2,458 · supp. 119')).toBeVisible();
  await expect(page.getByTestId('edge-pill').filter({ hasText: '3,189' })).toBeVisible();
  await expect(page.getByRole('status').filter({ hasText: 'Updated' })).toBeVisible();
  await expect(page.getByRole('region', { name: /Holdout uplift/ })).toContainText('95% CI +4.2 to +11.6');

  // add a Delay from the palette (click = viewport centre), then drag the Push output onto it
  await page.getByRole('button', { name: /^Delay/ }).click();
  const delay = page.locator('[data-node="delay1"]');
  await expect(delay).toBeVisible();
  await page.getByRole('button', { name: 'Undo' }).click();
  await expect(delay).toHaveCount(0);
  await page.getByRole('button', { name: 'Redo' }).click();
  await expect(delay).toBeVisible();
  const port = page.locator('[data-node="push"] [data-port="out"]');
  const pb = (await port.boundingBox())!;
  const db = (await delay.boundingBox())!;
  const before = sims.length;
  await page.mouse.move(pb.x + pb.width / 2, pb.y + pb.height / 2);
  await page.mouse.down();
  await page.mouse.move(db.x + 20, db.y + db.height / 2, { steps: 8 });
  await page.mouse.move(db.x + 30, db.y + db.height / 2, { steps: 2 });
  await page.mouse.up();
  await expect(page.getByRole('status').filter({ hasText: /Connected Push: Nudge/ })).toBeAttached();
  // the draft graph (with the new edge) is what gets simulated, and the new edge shows its count
  await expect.poll(() => sims.slice(before).some((b) => b.includes('"from":"push","port":"out","to":"delay1"'))).toBe(true);
  await expect(page.getByTestId('edge-pill').filter({ hasText: /^37/ })).toBeVisible();

  // keyboard: Delete removes the selected step; drag from palette onto the canvas adds one
  await delay.focus();
  await page.keyboard.press('Delete');
  await expect(delay).toHaveCount(0);
  await page.getByRole('button', { name: /^Exit/ }).dragTo(page.getByRole('application', { name: 'Journey canvas' }), { targetPosition: { x: 120, y: 600 } });
  await expect(page.locator('[data-node="exit1"]')).toBeVisible();
});

test('canvas: keyboard add menu, list view connect, validation pinned to nodes', async ({ page }) => {
  await richCanvas(page);
  await page.goto('/journeys/1');
  await expect(page.getByTestId('edge-pill').first()).toBeVisible();
  await page.locator('[data-node="email"]').focus();
  await page.keyboard.press('a');
  const filter = page.getByRole('combobox', { name: 'Filter step types' });
  await expect(filter).toBeFocused();
  await filter.fill('exi');
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-node="exit1"]')).toBeVisible();
  // List view: same steps, the new exit is connected after the email
  await page.keyboard.press('l');
  const row = page.getByRole('row').filter({ has: page.getByRole('button', { name: 'Email: Reminder', exact: true }) });
  await expect(row).toContainText('Exit');
  await row.getByRole('button', { name: 'Actions for Email: Reminder' }).click();
  await page.getByRole('menuitem', { name: 'Disconnect' }).click();
  const dlg = page.getByRole('dialog', { name: 'Connect Email: Reminder' });
  await dlg.getByLabel('Next step').selectOption('');
  await dlg.getByRole('button', { name: 'Disconnect' }).click();
  await expect(row).toContainText('not connected');

  // the API reports a problem: the toolbar counts it and the node is marked
  await page.route('**/api/journeys/1/simulate', async (r) => {
    const body = r.request().postDataJSON();
    const { simulateFor } = await import('./fixtures');
    const res = simulateFor(body.graph);
    res.validation = { valid: false, issues: [{ code: 'port_unconnected', severity: 'error', node_id: 'email', port: 'out', message: 'Email: Reminder has no next step' }] } as never;
    await r.fulfill({ json: res });
  });
  await page.keyboard.press('l');
  await page.locator('[data-node="split"]').focus();
  await page.keyboard.press('ArrowRight');
  const problems = page.getByRole('button', { name: '1 problem' });
  await expect(problems).toBeVisible();
  await expect(page.locator('[data-node="email"]')).toHaveAttribute('aria-label', /Problem: Email: Reminder has no next step/);
  await problems.click();
  await page.getByRole('button', { name: /has no next step/ }).click();
  await expect(page.locator('[data-node="email"]')).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog', { name: 'Email: Reminder' })).toContainText('has no next step');
});

test('canvas: publish shows API validation errors, pause toast, read-only version', async ({ page }) => {
  await richCanvas(page);
  await page.route('**/api/journeys/1/publish', (r) => r.fulfill({ status: 422, contentType: 'application/problem+json', body: JSON.stringify({
    type: 'about:blank', title: 'Graph invalid', status: 422, validation: { valid: false, issues: [{ code: 'port_unconnected', severity: 'error', node_id: 'wait', port: 'timeout', message: 'Wait for purchase has no timeout branch' }] } }) }));
  await page.route('**/api/journeys/1/status', (r) => r.fulfill({ json: { id: 1, name: 'Cart abandonment', status: 'paused', live_version: 3, revision: 7, has_unpublished_changes: true, active_enrollments: 212, graph: { goal: null, nodes: [], edges: [] }, versions: [{ version: 3, published_at: '2026-11-20T09:00:00Z', published_by: 'Demo Admin', node_count: 8, active_enrollments: 212 }], validation: { valid: true, issues: [] }, updated_at: '2026-11-26T10:00:00Z' } }));
  await page.goto('/journeys/1');
  await page.getByRole('button', { name: 'Publish v4' }).click();
  const dlg = page.getByRole('dialog', { name: 'Publish v4?' });
  await dlg.getByRole('button', { name: 'Publish v4' }).click();
  await expect(dlg).toContainText('Wait for purchase has no timeout branch');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Pause' }).click();
  await expect(page.getByTestId('toast').first()).toContainText('Journey paused. 212 profiles stay in place.');
  await expect(page.getByRole('button', { name: 'Resume' })).toBeVisible();
  await page.getByRole('button', { name: 'Version history' }).click();
  await page.getByRole('button', { name: /v3/ }).click();
  await expect(page.getByText(/Viewing v3, read only/)).toBeVisible();
  await page.getByRole('button', { name: 'Back to draft' }).click();
  await expect(page.getByText(/Viewing v3/)).toHaveCount(0);
});

test('canvas: simulator source, simulated trace and simulation error', async ({ page }) => {
  await richCanvas(page);
  await page.goto('/journeys/1');
  await expect(page.getByTestId('edge-pill').first()).toBeVisible();
  const req = page.waitForRequest((r) => r.url().endsWith('/simulate') && (r.postData() ?? '').includes('"kind":"simulator"'));
  await page.getByRole('radio', { name: 'Simulator' }).click();
  expect((await req).postDataJSON().source).toEqual({ kind: 'simulator', profiles: 1000, seed: 42 });
  await page.keyboard.press('t');
  await page.getByRole('dialog', { name: "Open a profile's trace" }).getByRole('button', { name: /Ada Lovelace/ }).click();
  const drawer = page.getByRole('dialog', { name: /Why did Ada Lovelace go this way/ });
  await expect(drawer).toContainText("plan = 'pro' failed");
  await expect(drawer).toContainText("Frequency cap 2 / 24 h hit by 'Welcome #1' at 09:02");
  await expect(drawer).toContainText('Simulated');
  await expectNoSeriousA11y(page, 'simulated trace');
  await page.keyboard.press('Escape');
  await page.route('**/api/journeys/1/simulate', (r) => r.fulfill(problem(503, 'Engine busy.')));
  await page.getByRole('radio', { name: 'Real events, 14 d' }).click();
  await expect(page.getByText('Simulation failed: Engine busy. Your draft is safe.')).toBeVisible();
  await expect(page.getByText('Out of date')).toBeVisible();
});

test('canvas: empty journey offers the starter graph and autosaves the draft', async ({ page }) => {
  await page.route('**/api/journeys/9', (r) => (r.request().method() === 'GET'
    ? r.fulfill({ json: { id: 9, name: 'Fresh', status: 'draft', live_version: null, revision: 1, has_unpublished_changes: true, active_enrollments: 0, graph: { goal: null, nodes: [], edges: [] }, versions: [], validation: { valid: false, issues: [] }, updated_at: '2026-11-26T10:00:00Z' } })
    : r.fallback()));
  await page.goto('/journeys/9');
  await expect(page.getByRole('heading', { name: 'Empty track' })).toBeVisible();
  await expectNoSeriousA11y(page, 'empty canvas');
  const save = page.waitForRequest((r) => r.url().endsWith('/api/journeys/9') && r.method() === 'PUT');
  await page.getByRole('button', { name: 'Use starter graph (Welcome series)' }).click();
  await expect(page.locator('[data-node="entry1"]')).toBeVisible();
  const body = (await save).postDataJSON();
  expect(body.graph.nodes).toHaveLength(8);
  expect(body.revision).toBe(1);
});

test('segments: rule edits re-count the audience through the API', async ({ page }) => {
  await page.goto('/segments');
  await expect(page.getByRole('heading', { level: 1, name: 'Segments' })).toBeVisible();
  const previews: unknown[] = [];
  await page.route('**/api/segments/preview', async (r) => {
    previews.push(r.request().postDataJSON());
    await r.fulfill({ json: { count: 1234, total_profiles: 4812, sample: [{ id: 17, external_id: 'u_0017', name: 'Ada Lovelace', email: 'ada@example.com', plan: 'pro', country: 'GB', timezone: 'Europe/London', signed_up_at: '2026-11-02T09:12:00Z', sessions_7d: 4 }] } });
  });
  await page.getByRole('button', { name: /New segment/ }).click();
  await page.getByLabel('Name', { exact: true }).fill('Engaged pros');
  await page.getByRole('button', { name: 'Add rule', exact: true }).click();
  await page.getByLabel('Rule 2 type').selectOption('event_count');
  await page.getByLabel('Rule 2 count').fill('3');
  await expect(page.getByRole('status').filter({ hasText: '1,234' })).toContainText('of 4,812 profiles');
  await expect(page.getByRole('link', { name: 'Ada Lovelace' })).toBeVisible();
  type P = { rules: { conditions: { kind: string; count?: number }[] } };
  await expect.poll(() => (previews.at(-1) as P | undefined)?.rules.conditions[1]).toMatchObject({ kind: 'event_count', count: 3 });
  await page.unroute('**/api/segments/preview');
  await page.route('**/api/segments/preview', (r) => r.fulfill({ json: { count: 0, total_profiles: 4812, sample: [] } }));
  await page.getByLabel('Rule 2 count').fill('300');
  await expect(page.getByText('No profiles match. Loosen a rule.')).toBeVisible();
  const create = page.waitForResponse((r) => r.url().endsWith('/api/segments') && r.request().method() === 'POST');
  await page.getByRole('button', { name: 'Create segment' }).click();
  expect((await create).status()).toBe(201);
  await expect(page.getByTestId('toast').first()).toContainText('Segment created');
});

test('messages: preview is rendered by the API, with the failing line marked', async ({ page }) => {
  await page.goto('/messages');
  // the mock's preview example is a render error
  await expect(page.getByText("Preview failed: unknown variable 'frist_name'.")).toBeVisible();
  await expect(page.getByRole('list', { name: 'Body with the failing line marked' })).toContainText('(error on this line)');
  await page.route('**/api/templates/preview', async (r) => {
    const b = r.request().postDataJSON();
    await r.fulfill({ json: { ok: true, subject: 'Hello Ada', body: b.body.replace('{{ first_name }}', 'Ada'), errors: [] } });
  });
  await page.getByLabel('Body', { exact: true }).fill('Hi {{ first_name }}, your cart misses you.');
  await expect(page.getByText('Hi Ada, your cart misses you.')).toBeVisible();
  await expect(page.getByText('Rendered for Ada Lovelace')).toBeVisible();
  await page.getByRole('button', { name: 'Save template' }).click();
  await expect(page.getByTestId('toast').first()).toContainText('Template saved');
  await page.getByRole('button', { name: 'Save guardrails' }).click();
  await expect(page.getByTestId('toast').filter({ hasText: 'Guardrails updated. They apply to the next simulation.' })).toBeVisible();
});

test('profiles: search, open detail, explain-trace', async ({ page }) => {
  await page.goto('/profiles');
  await page.keyboard.press('/');
  await expect(page.getByRole('searchbox', { name: 'Search profiles' })).toBeFocused();
  const search = page.waitForRequest((r) => r.url().includes('/api/profiles?') && r.url().includes('q=ada'));
  await page.keyboard.type('ada');
  await search;
  await page.getByRole('row', { name: /Ada Lovelace/ }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Ada Lovelace' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Journey memberships' }).or(page.locator('section[aria-labelledby="mem-h"]'))).toContainText('Onboarding');
  await page.getByRole('button', { name: /Trace for Onboarding/ }).click();
  const drawer = page.getByRole('dialog', { name: /Why did Ada Lovelace go this way/ });
  await expect(drawer).toContainText("plan = 'pro' passed");
  await expect(drawer).toContainText('sessions_7d = 2 < 3 failed');
  await expect(drawer).toContainText('Live');
  await expectNoSeriousA11y(page, 'profile trace');
  await page.keyboard.press('Escape');
  await page.route((u) => /\/api\/profiles\/\d+\/trace$/.test(u.pathname), (r) => r.fulfill(problem(404, 'Never entered.')));
  await page.getByRole('button', { name: /Trace for Onboarding/ }).click();
  await expect(drawer).toContainText('This profile has not entered this journey.');
});

test('journeys: n opens the new journey modal and creates one', async ({ page }) => {
  await page.goto('/journeys');
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0);
  await page.keyboard.press('n');
  const dlg = page.getByRole('dialog', { name: 'New journey' });
  await expect(dlg).toBeVisible();
  await dlg.getByLabel('Name').fill('Spring promo');
  const create = page.waitForRequest((r) => r.url().endsWith('/api/journeys') && r.method() === 'POST');
  await dlg.getByRole('button', { name: 'Create' }).click();
  const body = (await create).postDataJSON();
  expect(body.name).toBe('Spring promo');
  expect(body.graph.nodes.length).toBe(8);
  await expect(page).toHaveURL(/\/journeys\/2$/);
});
