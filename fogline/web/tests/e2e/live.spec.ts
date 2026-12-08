import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, fulfill, signIn } from './helpers';
import { idleLive } from '../fixtures/data';

test.describe('Live', () => {
  test.beforeEach(async ({ context }) => signIn(context));

  test('empty state: waiting for Dota, run a simulated match', async ({ page }) => {
    await fulfill(page, '**/api/live', idleLive);
    await page.goto('/#/live');
    await expect(page.getByRole('heading', { name: 'Waiting for Dota…' })).toBeVisible();
    await expect(page.getByText("Start a match with Fogline's config installed. Fogline will pick it up when the first packet arrives.")).toBeVisible();
    await expect(page.getByText('Not connected')).toBeVisible();
    await expect(page.getByRole('link', { name: 'Open setup' })).toBeVisible();
    await expectNoSeriousA11y(page);

    const start = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/api/simulator/start'));
    await page.getByRole('button', { name: 'Run simulated match' }).click();
    expect((await start).postDataJSON()).toEqual({ speed: 10 });
    await expect(page.getByRole('status').filter({ hasText: 'Simulated match started at 10x' })).toBeVisible();
  });

  test('live match from the mock, polling fallback when the stream ends', async ({ page }) => {
    let polls = 0;
    page.on('request', (r) => {
      if (new URL(r.url()).pathname === '/api/live') polls++;
    });
    await page.goto('/#/live');
    await expect(page.getByRole('heading', { name: 'Shadow Fiend, Radiant side' })).toBeVisible();
    await expect(page.getByText('Receiving, 0.4s ago')).toBeVisible();
    await expect(page.getByRole('group', { name: 'Net worth' })).toBeVisible();
    await expect(page.getByRole('group', { name: 'Level' })).toContainText('Alive, buyback ready');
    await expect(page.getByRole('img', { name: /Net worth .* at 18:1[01]/ })).toBeVisible();
    await expect(page.getByRole('log', { name: 'Moments' })).toContainText('Unspent gold');
    await expect(page.getByText('vs your median: 1:20 late')).toBeVisible();
    // Prism can't hold an SSE stream open, so the page falls back to GET /api/live every 2 s.
    await expect.poll(() => polls, { timeout: 8000 }).toBeGreaterThanOrEqual(3);
    await expectNoSeriousA11y(page);

    await page.keyboard.press('r');
    await expect(page.getByText('Chart paused. Press r to follow.')).toBeVisible();
  });

  test('ended banner links to the review', async ({ page }) => {
    await page.route('**/api/live', async (route) => {
      const res = await route.fetch();
      const body = await res.json();
      await route.fulfill({ response: res, json: { ...body, status: 'ended', ended: { result: 'loss', duration_s: 2472 } } });
    });
    await page.goto('/#/live');
    await expect(page.getByText('Match ended. 41:12, loss.')).toBeVisible();
    await page.getByRole('link', { name: 'Open review' }).click();
    await expect(page).toHaveURL(/#\/matches\/31$/);
  });

  test('connection lost shows retry', async ({ page }) => {
    await page.route('**/api/live', (r) => r.abort('connectionrefused'));
    await page.goto('/#/live');
    await expect(page.getByRole('heading', { name: /Lost the live connection\. Retrying in \ds\./ })).toBeVisible();
    await page.unroute('**/api/live');
    await page.getByRole('button', { name: 'Retry now' }).click();
    await expect(page.getByRole('heading', { name: 'Shadow Fiend, Radiant side' })).toBeVisible();
  });
});
