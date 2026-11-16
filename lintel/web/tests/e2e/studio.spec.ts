import { test, expect, axe, POLICY } from './fixtures';

test('studio: edit -> simulate -> impact -> publish', async ({ authed: page }) => {
  const evalBodies: { path: string; body: { rules?: { enabled: boolean }[] } }[] = [];
  page.on('request', (r) => {
    if (r.method() === 'POST' && /\/(simulate|impact)$/.test(r.url())) evalBodies.push({ path: r.url(), body: r.postDataJSON() });
  });
  await page.goto(`/policies/${POLICY}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Payroll policy' })).toBeVisible();
  const rules = page.getByRole('list', { name: 'Rules, in priority order' });
  await expect(rules.getByRole('listitem')).toHaveCount(2); // rule + fixed default rule
  await expect(page.getByRole('grid', { name: /Impact vs v\d+/ })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Simulation result' }).getByRole('list', { name: 'Decision trace' })).toBeVisible();
  await expect(page.getByLabel('Impact counters')).toContainText(/newly denied/);
  await axe(page, 'studio');
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.waitForTimeout(300);
  await axe(page, 'studio-dark');
  await page.emulateMedia({ colorScheme: 'light' });

  // Toggle the rule: autosave (PUT draft with revision) + simulate + impact with the UNSAVED rules in the body.
  evalBodies.length = 0;
  const put = page.waitForRequest((r) => r.method() === 'PUT' && r.url().endsWith(`/policies/${POLICY}/draft`));
  await rules.getByRole('switch').first().click();
  await expect.poll(() => evalBodies.filter((b) => b.path.endsWith('/impact')).length).toBeGreaterThan(0);
  await expect.poll(() => evalBodies.filter((b) => b.path.endsWith('/simulate')).length).toBeGreaterThan(0);
  for (const b of evalBodies) expect(b.body.rules?.[0]?.enabled).toBe(false);
  const putBody = (await put).postDataJSON();
  expect(putBody).toMatchObject({ revision: expect.any(Number), default_action: { type: 'deny' } });
  await expect(page.getByText('Saved just now', { exact: true })).toBeVisible();

  // Keyboard: add a rule with `n`, rename it, move it with Alt+Up and hear the announcement.
  await page.locator('main').click({ position: { x: 5, y: 5 } });
  await page.keyboard.press('n');
  const name = page.getByLabel('Rule name');
  await expect(name).toBeFocused();
  await name.fill('Block high risk');
  await name.press('Enter');
  const newRow = rules.getByRole('listitem', { name: /2\. Block high risk/ });
  await expect(newRow).toBeFocused();
  await page.keyboard.press('Alt+ArrowUp');
  await expect(page.getByText('Block high risk moved to position 1 of 2.')).toBeAttached();
  await expect(rules.getByRole('listitem').first()).toHaveAccessibleName(/^1\. Block high risk/);

  // Condition editor: add risk >= high
  await rules.getByRole('button', { name: 'Add condition to Block high risk' }).click();
  const pop = page.getByRole('dialog', { name: 'Add condition' });
  await pop.getByLabel('Field').selectOption('risk');
  await pop.getByText('High', { exact: true }).click();
  await pop.getByRole('button', { name: 'Apply' }).click();
  await expect(rules.getByRole('button', { name: 'Edit condition risk >= high' })).toBeVisible();

  // Undo removes the condition again
  await page.keyboard.press('Control+z');
  await expect(rules.getByRole('button', { name: 'Edit condition risk >= high' })).toHaveCount(0);

  // Heatmap: cell popover + expand group
  await page.getByRole('gridcell').getByRole('button').first().click();
  await expect(page.getByRole('button', { name: 'Trace a sample user' })).toBeVisible();
  await page.keyboard.press('Escape');
  const expand = page.waitForRequest((r) => r.url().endsWith('/impact') && !!r.postDataJSON().expand_group_ids);
  await page.getByRole('button', { name: /Expand Contractors to people/ }).click();
  await expand;
  const ctxWait = page.waitForRequest((r) => r.url().endsWith('/impact') && !!r.postDataJSON().context);
  await page.getByRole('switch', { name: 'Use simulator context' }).click();
  const ctxReq = await ctxWait;
  expect(ctxReq.postDataJSON().context).toMatchObject({ platform: expect.any(String), risk: expect.any(String) });

  // Publish
  await page.getByRole('button', { name: 'Publish…' }).click();
  const dlg = page.getByRole('dialog', { name: /^Publish \d+ changes? to Payroll policy\?$/ });
  await expect(dlg.getByRole('listitem').first()).toBeVisible();
  await expect(dlg).toContainText(/newly denied/);
  await axe(page, 'publish-modal');
  const pub = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/versions'));
  await dlg.getByRole('button', { name: /^Publish v\d+$/ }).click();
  expect((await pub).postDataJSON()).toMatchObject({ based_on_version: expect.any(Number), draft_revision: expect.any(Number) });
  await expect(page.getByText(/^Published v\d+\.$/)).toBeVisible();
});

test('studio: publish conflict shows the reload toast; history drawer + revert confirm', async ({ authed: page }) => {
  await page.goto(`/policies/${POLICY}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Payroll policy' })).toBeVisible();
  await expect(page.getByRole('grid')).toBeVisible();
  await page.route('**/versions', (route) =>
    route.request().method() === 'POST'
      ? route.fulfill({ status: 409, contentType: 'application/problem+json', body: JSON.stringify({ type: 'urn:lintel:problem:version-conflict', title: 'Conflict', status: 409 }) })
      : route.continue(),
  );
  await page.keyboard.press('Control+Enter');
  const dlg = page.getByRole('dialog', { name: /^Publish/ });
  await dlg.getByRole('button', { name: /^Publish v\d+$/ }).click();
  await expect(page.getByRole('alert').filter({ hasText: /Couldn't publish. Someone else published v\d+ first. Reload the draft to review changes./ })).toBeVisible();
  await page.getByRole('button', { name: 'Reload' }).click();

  await page.getByRole('button', { name: 'History' }).click();
  const drawer = page.getByRole('dialog', { name: 'Publish history' });
  await expect(drawer.getByText('v14')).toBeVisible();
  await axe(page, 'history');
  await drawer.getByRole('button', { name: 'View' }).first().click();
  await expect(drawer.getByText('Default rule')).toBeVisible();
});

test('studio: draft autosave 409 reloads the latest draft', async ({ authed: page }) => {
  await page.goto(`/policies/${POLICY}`);
  await expect(page.getByRole('grid')).toBeVisible();
  await page.route('**/draft', (route) =>
    route.request().method() === 'PUT'
      ? route.fulfill({ status: 409, contentType: 'application/problem+json', body: JSON.stringify({ type: 'urn:lintel:problem:draft-conflict', title: 'Conflict', status: 409 }) })
      : route.continue(),
  );
  await page.getByRole('list', { name: 'Rules, in priority order' }).getByRole('switch').first().click();
  await expect(page.getByRole('alert').filter({ hasText: 'Someone else changed this draft' })).toBeVisible();
  await expect(page.getByRole('list', { name: 'Rules, in priority order' }).getByRole('switch').first()).toHaveAttribute('aria-checked', 'true');
});
