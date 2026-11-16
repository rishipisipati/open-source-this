import { expect, test } from '@playwright/test';
import { signIn, useBigFleet } from './helpers';

test.describe('core flows (Prism mock)', () => {
  test('sign in: error copy, then success lands on Fleet', async ({ page, context, baseURL }) => {
    await page.goto('/');
    await expect(page).toHaveURL(/\/signin/);
    await expect(page.getByRole('heading', { name: 'Sign in to your fleet' })).toBeVisible();
    await expect(page.getByText('Demo instance:')).toBeVisible();

    await page.route('**/api/auth/login', (r) =>
      r.fulfill({ status: 401, contentType: 'application/problem+json', json: { type: 'about:blank', title: 'Unauthorized', status: 401, code: 'invalid_credentials' } })
    );
    await page.getByLabel('Email').fill('admin@muster.local');
    await page.getByLabel('Password').fill('wrong');
    await page.getByRole('button', { name: 'Sign in' }).click();
    await expect(page.getByRole('alert')).toHaveText("That email and password don't match. Check both and try again.");
    await expect(page.getByLabel('Password')).toBeFocused();

    await page.unroute('**/api/auth/login');
    await signIn(context, baseURL!); // Prism does not set a usable cookie
    await page.getByLabel('Password').fill('muster-demo');
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(/\/$/);
    await expect(page.getByRole('heading', { name: 'Fleet', level: 1 })).toBeVisible();
  });

  test('fleet grid renders and a tile opens the device drawer', async ({ page, context, baseURL }) => {
    await signIn(context, baseURL!);
    await page.goto('/');
    const grid = page.getByRole('grid', { name: /Fleet health, 1 device/ });
    await expect(grid).toBeVisible();
    const tile = grid.getByRole('gridcell', { name: /HD-FRONTDESK-03/ });
    await expect(tile).toHaveAttribute('aria-label', /Windows workstation/);
    await tile.click();
    const drawer = page.getByRole('dialog', { name: /HD-FRONTDESK-03 details/ });
    await expect(drawer).toBeVisible();
    await expect(drawer.getByText('CPU high')).toBeVisible();
    await expect(drawer.getByRole('button', { name: /Open full page/ })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(drawer).toBeHidden();
    await expect(tile).toBeFocused();
    // polling fallback banner (Prism cannot stream SSE)
    await expect(page.getByText('Live updates paused. Polling every 10 s.')).toBeVisible();
  });

  test('fleet keyboard: roving focus, arrows, Enter opens drawer, hover card', async ({ page, context, baseURL }) => {
    await signIn(context, baseURL!);
    const snap = await useBigFleet(page);
    await page.goto('/');
    const grid = page.getByRole('grid', { name: `Fleet health, ${snap.devices.length} devices` });
    await expect(grid).toBeVisible();
    // exactly one tab stop in the grid
    await expect(grid.locator('[role=gridcell][tabindex="0"]')).toHaveCount(1);
    const first = grid.locator('[role=gridcell][tabindex="0"]');
    await first.focus();
    const firstLabel = await first.getAttribute('aria-label');
    await page.keyboard.press('ArrowRight');
    const second = page.locator(':focus');
    expect(await second.getAttribute('aria-label')).not.toBe(firstLabel);
    await page.keyboard.press('ArrowLeft');
    expect(await page.locator(':focus').getAttribute('aria-label')).toBe(firstLabel);
    await page.keyboard.press('ArrowDown');
    await expect(page.locator(':focus')).toHaveAttribute('role', 'gridcell');
    await page.keyboard.press('PageDown');
    await expect(page.locator(':focus')).toHaveAttribute('role', 'gridcell');
    // hover card on keyboard focus after 300 ms
    await expect(page.getByRole('tooltip')).toBeVisible();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('dialog', { name: /details/ })).toBeVisible();
    await expect(page).toHaveURL(/device=/);
    // x selects, selection bar appears
    await page.keyboard.press('Escape');
    await page.keyboard.press('x');
    await expect(page.getByRole('region', { name: 'Selection' })).toContainText('1 selected');
  });

  test('alerts: a acknowledges with toast and undo', async ({ page, context, baseURL }) => {
    await signIn(context, baseURL!);
    await page.goto('/alerts');
    const list = page.getByRole('listbox', { name: /Alerts/ });
    await expect(list.getByRole('option')).toHaveCount(1);
    await expect(page.getByRole('heading', { name: /HD-FRONTDESK-03 · CPU high/ })).toBeVisible();
    await expect(page.getByText('CPU above 90% for 3 consecutive samples')).toBeVisible();
    await expect(page.getByText(/Opens after 3 breaches/)).toBeVisible();
    const ack = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/ack'));
    await page.keyboard.press('a');
    await ack;
    const toast = page.getByRole('status').filter({ hasText: 'Acknowledged HD-FRONTDESK-03 · CPU high' });
    await expect(toast).toBeVisible();
    // filter is Open, so the acknowledged row leaves the list
    await expect(list.getByRole('option')).toHaveCount(0);
    const reopen = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/reopen'));
    await toast.getByRole('button', { name: 'Undo' }).click();
    await reopen;
  });

  test('automation: run a script on a device', async ({ page, context, baseURL }) => {
    await signIn(context, baseURL!);
    await page.goto('/automation/scripts');
    await expect(page.getByRole('textbox', { name: 'Script body' })).toHaveValue(/Get-ChildItem/);
    await page.getByRole('button', { name: /^Run\.\.\./ }).click();
    const modal = page.getByRole('dialog', { name: 'Run Clear temp files' });
    await expect(modal).toBeVisible();
    await expect(modal.getByText('Will run on 0 devices.')).toBeVisible();
    await modal.getByRole('checkbox', { name: /nw-db-01/ }).check(); // Prism's /api/devices example
    await expect(modal.getByText('Will run on 1 device.')).toBeVisible();
    const post = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/api/runs'));
    await modal.getByRole('button', { name: 'Run on 1 device' }).click();
    const req = await post;
    expect(req.postDataJSON().device_ids).toHaveLength(1);
    await expect(page.getByRole('status').filter({ hasText: /Run started on \d+ devices?/ })).toBeVisible();
    await page.getByRole('status').getByRole('button', { name: 'View' }).click();
    await expect(page).toHaveURL(/\/automation\/runs\?run=/);
    await expect(page.getByRole('log')).toBeVisible();
  });

  test('patches: approve a patch, then start a draft rollout', async ({ page, context, baseURL }) => {
    await signIn(context, baseURL!);
    // Prism always returns the halted example; present it as a draft so Start is available.
    await page.route(/\/api\/rollouts\/[0-9a-f-]+$/, async (route) => {
      if (route.request().method() !== 'GET') return route.continue();
      const res = await route.fetch();
      const body = await res.json();
      body.state = 'draft';
      body.halt_reason = null;
      body.started_at = null;
      body.current_ring = null;
      body.failed_devices = [];
      body.rings = body.rings.map((r: Record<string, unknown>) => ({ ...r, installed: 0, failed: 0, pending: r.device_count, state: 'waiting' }));
      await route.fulfill({ response: res, json: body });
    });
    await page.goto('/patches/catalogue');
    await page.getByRole('button', { name: 'Approve' }).click();
    const modal = page.getByRole('dialog', { name: 'Approve KB5041-3' });
    await expect(modal).toContainText('It deploys to Canary');
    await expect(modal.getByRole('button', { name: 'Cancel' })).toBeFocused();
    await modal.getByRole('button', { name: 'Approve rollout' }).click();
    await expect(page).toHaveURL(/\/patches\/rollouts\/[0-9a-f-]+/);
    await expect(page.getByRole('group', { name: /Canary ring, 0 of 12 installed/ })).toBeVisible();
    const start = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/start'));
    await page.getByRole('button', { name: /^Start/ }).click();
    await start;
    await expect(page.getByRole('status').filter({ hasText: 'Rollout started. Canary deploys to 12 devices.' })).toBeVisible();
    // Prism answers with the halted example: banner + lanes reflect it
    await expect(page.getByRole('alert').filter({ hasText: 'Rollout halted at Early' })).toBeVisible();
    await expect(page.getByRole('progressbar', { name: 'Early installed' })).toHaveAttribute('aria-valuenow', '22');
  });

  test('command palette finds pages and devices', async ({ page, context, baseURL }) => {
    await signIn(context, baseURL!);
    await page.goto('/');
    await expect(page.getByRole('grid')).toBeVisible();
    await page.keyboard.press('Control+k');
    const box = page.getByRole('combobox', { name: 'Search devices, pages and actions' });
    await expect(box).toBeFocused();
    await box.fill('nw-db');
    await expect(page.getByRole('option', { name: /^nw-db-01/ })).toBeVisible();
    await box.fill('patches roll');
    await expect(page.getByRole('option', { name: /Patches: Rollouts/ })).toBeVisible();
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(/\/patches\/rollouts/);
    await page.keyboard.press('g');
    await page.keyboard.press('a');
    await expect(page).toHaveURL(/\/alerts/);
  });
});
