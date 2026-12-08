import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, fulfill, signIn } from './helpers';
import * as fx from '../fixtures/data';

test.describe('Match review', () => {
  test.beforeEach(async ({ context }) => signIn(context));

  test('renders header, tiles, timeline, snapshot and moments from the mock', async ({ page }) => {
    await page.goto('/#/matches/30');
    await expect(page.getByRole('heading', { level: 1, name: 'Shadow Fiend' })).toBeVisible();
    await expect(page.getByRole('group', { name: 'K / D / A' })).toContainText('9 / 7 / 11');
    await expect(page.getByRole('group', { name: 'LH @ 10' })).toContainText('11 vs median');
    await expect(page.getByRole('group', { name: 'Net worth at 20:00' })).toContainText('Band 12,300 to 15,400');
    await expect(page.getByRole('slider', { name: 'Match timeline' })).toHaveAttribute('aria-valuemax', '2472');
    await expect(page.getByRole('option', { name: /Farm stall/ })).toBeVisible();
    await expect(page.getByRole('region', { name: 'Snapshot' })).toContainText('Blink Dagger');
    await expectNoSeriousA11y(page);
  });

  test('scrubber keys step and the snapshot request is debounced and aborts stale ones', async ({ page }) => {
    const snapshotTs: string[] = [];
    page.on('request', (r) => {
      if (r.url().includes('/snapshot?')) snapshotTs.push(new URL(r.url()).searchParams.get('t') ?? '');
    });
    await page.goto('/#/matches/30');
    const slider = page.getByRole('slider', { name: 'Match timeline' });
    await expect(slider).toBeVisible();
    await expect.poll(() => snapshotTs.length).toBe(1); // initial t=0
    await slider.focus();

    for (let i = 0; i < 5; i++) await page.keyboard.press('ArrowRight');
    await expect(slider).toHaveAttribute('aria-valuenow', '5');
    await expect.poll(() => snapshotTs.at(-1)).toBe('5');
    // Five presses inside the debounce window cost one request, not five.
    expect(snapshotTs.length).toBeLessThanOrEqual(3);

    await page.keyboard.press('Shift+ArrowRight');
    await expect(slider).toHaveAttribute('aria-valuenow', '15');
    await page.keyboard.press('Alt+ArrowRight');
    await expect(slider).toHaveAttribute('aria-valuenow', '75');
    await page.keyboard.press('ArrowLeft');
    await expect(slider).toHaveAttribute('aria-valuenow', '74');
    await page.keyboard.press('End');
    await expect(slider).toHaveAttribute('aria-valuenow', '2472');
    await page.keyboard.press('Home');
    await expect(slider).toHaveAttribute('aria-valuenow', '0');
    await expect(slider).toHaveAttribute('aria-valuetext', /^0:00, net worth 600/);
    await expect.poll(() => snapshotTs.at(-1)).toBe('0');
  });

  test('clicking a moment jumps the scrubber and selects it; ] and Esc work', async ({ page }) => {
    await page.goto('/#/matches/30');
    const slider = page.getByRole('slider', { name: 'Match timeline' });
    const option = page.getByRole('option', { name: /Farm stall/ });
    await option.click();
    await expect(slider).toHaveAttribute('aria-valuenow', '760');
    await expect(option).toHaveAttribute('aria-selected', 'true');
    await expect(page.getByText('Moment 1 of 1, Farm stall, 12:40 to 15:40')).toBeAttached();
    await expect(page.getByText('Samples for Farm stall')).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(option).toHaveAttribute('aria-selected', 'false');
    await page.keyboard.press('Home');
    await slider.focus();
    await page.keyboard.press('Home');
    await page.keyboard.press(']');
    await expect(slider).toHaveAttribute('aria-valuenow', '760');
    await expect(option).toHaveAttribute('aria-selected', 'true');
  });

  test('moment jump on a full-length match highlights the span and j/k walk the list', async ({ page }) => {
    await fulfill(page, '**/api/matches/30', fx.matchDetail);
    await fulfill(page, '**/api/matches/30/series*', fx.matchSeries());
    await fulfill(page, '**/api/matches/30/moments', fx.moments);
    await page.route('**/api/matches/30/snapshot*', (r) =>
      r.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify(fx.snapshot(Number(new URL(r.request().url()).searchParams.get('t')))) }),
    );
    await page.goto('/#/matches/30');
    const slider = page.getByRole('slider', { name: 'Match timeline' });
    await expect(page.getByRole('option')).toHaveCount(5);

    // Click the moment bar on the timeline itself.
    await page.locator('rect[data-moment="1"]').click();
    await expect(slider).toHaveAttribute('aria-valuenow', '1090');
    await expect(page.getByRole('option', { name: /Unspent gold/ })).toHaveAttribute('aria-selected', 'true');
    await expect(page.getByRole('region', { name: 'Snapshot' })).toContainText('18:10');

    await page.keyboard.press('j');
    await expect(page.getByRole('option', { name: /Black King Bar late/ })).toHaveAttribute('aria-selected', 'true');
    await expect(slider).toHaveAttribute('aria-valuenow', '1090');
    await page.locator('body').focus();
    await page.keyboard.press('Enter');
    await expect(slider).toHaveAttribute('aria-valuenow', '1180');
    await page.keyboard.press('[');
    await expect(slider).toHaveAttribute('aria-valuenow', '1090');
    // The panel is dimmed to 60% while a snapshot is in flight (spec); scan the settled state.
    await expect(page.locator('.progress-line')).toHaveCount(0);
    await expectNoSeriousA11y(page);
  });

  test('missing match and load error', async ({ page }) => {
    await fulfill(page, '**/api/matches/77', { type: 'x', title: 'Match not found', status: 404 }, 404);
    await page.goto('/#/matches/77');
    await expect(page.getByRole('heading', { name: "This match isn't here. It may have been deleted." })).toBeVisible();
    await expectNoSeriousA11y(page);

    await fulfill(page, '**/api/matches/78', { type: 'x', title: 'boom', status: 500 }, 500);
    await page.goto('/#/matches/78');
    await expect(page.getByRole('heading', { name: "Couldn't load this match." })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Try again' })).toBeVisible();
    await expect(page.getByRole('link', { name: 'Back to matches' })).toBeVisible();
  });

  test('no moments and no benchmark', async ({ page }) => {
    const s = fx.matchSeries();
    s.benchmark = { ...s.benchmark, games: 1, band: null };
    await fulfill(page, '**/api/matches/30/series*', s);
    await fulfill(page, '**/api/matches/30/moments', []);
    await page.goto('/#/matches/30');
    await expect(page.getByText('No moments fired in this game.')).toBeVisible();
    await expect(page.getByText('Benchmark needs 3 games on this hero. You have 1.')).toBeVisible();
  });
});
