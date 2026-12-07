import { test, expect, failApi } from './fixtures';

test('overview shows KPIs, matrix and the live policy simulator', async ({ authed: page }) => {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Overview', level: 1 })).toBeVisible();
  for (const k of ['Flaky tests', 'Broken tests', 'Re-runs caused', 'CI minutes lost']) {
    await expect(page.getByRole('region', { name: k })).toBeVisible();
  }
  const grid = page.getByRole('grid', { name: /Flake matrix/ });
  await expect(grid.getByRole('row')).toHaveCount(2);
  const sim = page.getByRole('complementary', { name: 'Policy simulator' });
  await expect(sim.getByText('draft, not enforced')).toBeVisible();
  await expect(sim.getByText('Risk: hidden fails')).toBeVisible();
  await expect(
    sim.getByRole('list', { name: 'Tests the policy would change' }).getByRole('listitem'),
  ).not.toHaveCount(0);
});

test('slider changes are debounced, stale previews aborted, URL updated', async ({ authed: page }) => {
  await page.goto('/');
  const sim = page.getByRole('complementary', { name: 'Policy simulator' });
  await expect(sim.getByText(/\d+ in · \d+ out/)).toBeVisible();
  await page.waitForTimeout(400);
  const bodies: string[] = [];
  const aborted: string[] = [];
  page.on('request', (r) => r.url().endsWith('/policy/preview') && bodies.push(r.postData() ?? ''));
  page.on('requestfailed', (r) => r.url().endsWith('/policy/preview') && aborted.push(r.postData() ?? ''));
  const slider = page.getByRole('slider', { name: 'Min flip rate' });
  // A burst of input events inside one task: debounce collapses them into one request.
  await slider.evaluate((el: HTMLInputElement) => {
    for (let v = 11; v <= 17; v++) {
      el.value = String(v);
      el.dispatchEvent(new Event('input', { bubbles: true }));
    }
  });
  await expect.poll(() => bodies.length).toBe(1);
  await page.waitForTimeout(300);
  expect(bodies.length).toBe(1);
  expect(JSON.parse(bodies[0]).min_flip_rate).toBeCloseTo(0.17, 5);
  expect(page.url()).toContain('flip=17');
  await expect(slider).toHaveAttribute('aria-valuetext', '17 percent');

  // A slow response is aborted when a newer draft arrives; the panel shows "updating" meanwhile.
  let first = true;
  await page.route('**/policy/preview', async (r) => {
    if (first) {
      first = false;
      await new Promise((res) => setTimeout(res, 1500));
    }
    await r.fallback().catch(() => {});
  });
  await slider.focus();
  await page.keyboard.press('Shift+ArrowRight');
  await expect.poll(() => bodies.length).toBe(2);
  await expect(sim.locator('.indet')).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await expect.poll(() => aborted.length).toBe(1);
  await expect(sim.locator('.indet')).toHaveCount(0);
  expect(JSON.parse(bodies[bodies.length - 1]).min_flip_rate).toBeCloseTo(0.23, 5);
  await expect(sim.getByText(/\d+ in · \d+ out/)).toBeVisible();

  // window segmented control is part of the draft
  await sim.getByRole('radio', { name: '7d' }).click();
  await expect(page).toHaveURL(/win=7/);
});

test('preview failure keeps the previous result and offers retry', async ({ authed: page }) => {
  await page.goto('/');
  const sim = page.getByRole('complementary', { name: 'Policy simulator' });
  await expect(sim.getByText(/\d+ in · \d+ out/)).toBeVisible();
  await failApi(page, '**/policy/preview');
  await page.getByRole('slider', { name: 'Min evidence pairs' }).focus();
  await page.keyboard.press('ArrowRight');
  await expect(sim.getByRole('alert')).toContainText('Preview failed. Showing the previous result.');
  await expect(sim.getByText(/\d+ in · \d+ out/)).toBeVisible();
  await page.unroute('**/policy/preview');
  await sim.getByRole('button', { name: 'Retry' }).click();
  await expect(sim.getByRole('alert')).toHaveCount(0);
});

test('matrix is keyboard navigable: arrows, Enter opens run drawer, r opens test', async ({
  authed: page,
}) => {
  await page.goto('/');
  const grid = page.getByRole('grid', { name: /Flake matrix/ });
  await grid.focus();
  await page.keyboard.press('ArrowRight');
  await expect(grid).toHaveAttribute('aria-activedescendant', 'mx-0-0');
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog');
  await expect(drawer).toBeVisible();
  await expect(drawer.getByText('Attempt 1')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(drawer).toHaveCount(0);
  await expect(grid).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('r');
  await expect(page).toHaveURL(/\/tests\/\d+$/);
});

test('apply policy confirms with counts and expiry', async ({ authed: page }) => {
  await page.goto('/');
  const sim = page.getByRole('complementary', { name: 'Policy simulator' });
  await expect(sim.getByText(/\d+ in · \d+ out/)).toBeVisible();
  await sim.getByRole('button', { name: 'Apply policy' }).click();
  const modal = page.getByRole('alertdialog');
  await expect(modal).toContainText('real failures would be hidden');
  await expect(modal.getByLabel('Expires in (days)')).toHaveValue('14');
  await modal.getByRole('button', { name: /^Quarantine \d+ tests? for 14 days$/ }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Applied policy:' })).toBeVisible();
});

test('window keys [ and ] change the analysis window', async ({ authed: page }) => {
  await page.goto('/');
  await expect(page.getByRole('grid', { name: /Flake matrix/ })).toBeVisible();
  await page.keyboard.press('[');
  await expect(page).toHaveURL(/w=14/);
  await expect(
    page.getByRole('radiogroup', { name: 'Analysis window' }).getByRole('radio', { name: '14d' }),
  ).toHaveAttribute('aria-checked', 'true');
});

test('overview error and empty states', async ({ authed: page }) => {
  await failApi(page, '**/api/v1/projects/*/overview*');
  await page.goto('/');
  await expect(page.getByText("Couldn't load the overview.")).toBeVisible();
  await expect(page.getByText('request id e2e-req-1')).toBeVisible();
  await page.unroute('**/api/v1/projects/*/overview*');
  await page.route('**/api/v1/projects/*/overview*', (r) =>
    r.fulfill({
      json: {
        window_days: 30,
        computed_at: null,
        runs: 0,
        evidence_pairs: 0,
        kpis: Object.fromEntries(
          ['flaky_tests', 'broken_tests', 'reruns_caused', 'ci_ms_lost'].map((k) => [
            k,
            { value: 0, previous: null, series: [] },
          ]),
        ),
      },
    }),
  );
  await page.getByRole('button', { name: 'Retry' }).click();
  await expect(page.getByText('Nothing to analyze yet')).toBeVisible();
  await page.getByRole('link', { name: 'Set up ingest' }).click();
  await expect(page).toHaveURL(/\/runs$/);
});
