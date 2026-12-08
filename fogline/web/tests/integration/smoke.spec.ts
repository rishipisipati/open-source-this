import { test, expect } from '@playwright/test';

// Run by the lead against a REAL API: FOGLINE_WEB_URL=http://127.0.0.1:4173 npm run test:integration
// (e.g. `API_PROXY=http://127.0.0.1:7340 npm run build && npm run preview`, or the nginx container).
// Signs in as the seeded demo user, walks every screen, starts then stops the simulator,
// and checks that Live picks up the simulated match.

test('smoke: sign in, every screen, simulator round trip', async ({ page }) => {
  const failures: string[] = [];
  page.on('response', (r) => {
    const u = new URL(r.url());
    if (u.pathname.startsWith('/api/') && r.status() >= 500) failures.push(`${r.status()} ${u.pathname}`);
  });

  // Sign-in
  await page.goto('/#/signin');
  await expect(page.getByLabel('Email')).toBeFocused();
  await page.getByLabel('Email').fill('demo@fogline.local');
  await page.getByLabel('Password').fill('fogline-demo');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page).toHaveURL(/#\/(matches|live)$/);

  // Matches: the seed has about 30 matches.
  await page.goto('/#/matches');
  const rows = page.getByRole('table', { name: 'Recorded matches' }).locator('tbody tr');
  await expect(rows.first()).toBeVisible();
  expect(await rows.count()).toBeGreaterThan(5);
  await page.keyboard.press('j');
  await expect(rows.nth(1)).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/#\/matches\/\d+$/);

  // Match review: timeline, snapshot at a scrubbed second, moments list.
  const slider = page.getByRole('slider', { name: 'Match timeline' });
  await expect(slider).toBeVisible();
  await slider.focus();
  const snap = page.waitForResponse((r) => r.url().includes('/snapshot?t=600') && r.status() === 200);
  await page.keyboard.press('Home');
  for (let i = 0; i < 10; i++) await page.keyboard.press('Alt+ArrowRight');
  await expect(slider).toHaveAttribute('aria-valuenow', '600');
  await snap;
  await expect(page.getByRole('region', { name: 'Snapshot' })).toContainText('10:00');
  await expect(page.getByRole('heading', { name: 'Moments' })).toBeVisible();

  // Trends
  await page.goto('/#/trends');
  await expect(page.getByRole('heading', { level: 1, name: 'Trends' })).toBeVisible();
  await expect(page.getByRole('img', { name: /^LH@10/ }).or(page.getByRole('heading', { name: 'Not enough games yet' }))).toBeVisible();
  await expect(page.getByRole('table', { name: 'Your benchmarks' })).toBeVisible();

  // Setup
  await page.goto('/#/setup');
  await expect(page.getByLabel(/gamestate_integration_fogline\.cfg/)).toContainText('"Fogline"');
  await expect(page.getByLabel('Unspent gold amount')).not.toHaveValue('');

  // Write action: start the simulator (stop a leftover run first).
  const sim = page.getByRole('region', { name: 'Simulator' });
  const stopBtn = sim.getByRole('button', { name: 'Stop' });
  if (await stopBtn.isVisible()) {
    await stopBtn.click();
    await expect(sim.getByRole('button', { name: 'Start' })).toBeVisible();
  }
  await sim.getByRole('radio', { name: '20x' }).click();
  await sim.getByRole('button', { name: 'Start' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Simulated match started at 20x' })).toBeVisible();
  await expect(sim.getByText(/Running at 20x/)).toBeVisible();

  // Live shows the simulated match within a few seconds.
  await page.keyboard.press('g');
  await page.keyboard.press('l');
  await expect(page).toHaveURL(/#\/live$/);
  await expect(page.getByRole('heading', { level: 1, name: /, (Radiant|Dire) side$/ })).toBeVisible({ timeout: 15_000 });
  await expect(page.getByText(/^Simulated match, /)).toBeVisible();
  await expect(page.getByText(/^Receiving, /)).toBeVisible({ timeout: 10_000 });

  // Stop it again.
  await page.goto('/#/setup');
  await page.getByRole('region', { name: 'Simulator' }).getByRole('button', { name: 'Stop' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Simulator stopped' })).toBeVisible();
  await expect(page.getByText('Not running.')).toBeVisible();

  expect(failures, failures.join('\n')).toEqual([]);
});
