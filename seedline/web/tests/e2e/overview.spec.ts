import { test, expect, problem } from './fixtures';

test('overview renders KPIs and advances the simulator', async ({ authed: page }) => {
  await page.goto('/#/overview');
  await expect(page.getByRole('heading', { level: 1, name: 'Overview' })).toBeVisible();
  await expect(page.getByRole('link', { name: /GMV last 30 days, \$78,950, up 12 percent/ })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Funnel by stage' })).toBeVisible();
  await expect(page.getByRole('link', { name: /requests waiting/ })).toBeVisible();
  const adv = page.waitForRequest((r) => r.url().endsWith('/sim/advance') && r.method() === 'POST');
  await page.keyboard.press('s');
  expect((await adv).postDataJSON()).toEqual({ days: 1 });
  await expect(page.getByText(/^Advanced to day 125\. 9 new requests, \d+ orders\.$/)).toBeVisible();
});

test('overview error state offers Retry', async ({ authed: page }) => {
  await page.route('**/api/v1/overview*', (r) => r.fulfill(problem(500, 'Internal')));
  await page.goto('/#/overview');
  await expect(page.getByText("Couldn't load the overview. Retry")).toBeVisible();
  await expect(page.getByRole('button', { name: 'Retry' })).toBeVisible();
});

test('g-chords navigate between screens', async ({ authed: page }) => {
  await page.goto('/#/overview');
  await expect(page.getByRole('heading', { level: 1, name: 'Overview' })).toBeVisible();
  await page.keyboard.press('g');
  await page.keyboard.press('u');
  await expect(page).toHaveURL(/#\/rules/);
  await page.keyboard.press('g');
  await page.keyboard.press('c');
  await expect(page.getByRole('heading', { level: 1, name: 'Creators' })).toBeVisible();
  await page.keyboard.press('?');
  await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
});
