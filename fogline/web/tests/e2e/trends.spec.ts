import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, fulfill, signIn } from './helpers';
import { heroes } from '../fixtures/data';

test.describe('Trends', () => {
  test.beforeEach(async ({ context }) => signIn(context));

  test('renders charts, item timings and benchmarks; hero switch refetches', async ({ page }) => {
    const urls: string[] = [];
    page.on('request', (r) => r.url().includes('/api/trends') && urls.push(r.url()));
    await page.goto('/#/trends');
    await expect(page.getByRole('img', { name: /^LH@10 went from 38 to 38 over 1 matches/ })).toBeVisible();
    await expect(page.getByRole('img', { name: /^GPM/ })).toBeVisible();
    await expect(page.getByRole('img', { name: /^Deaths per game/ })).toBeVisible();
    await expect(page.getByRole('table', { name: 'Item timings' })).toContainText('Black King Bar');
    await expect(page.getByRole('table', { name: 'Item timings' })).toContainText('19:40');
    await expect(page.getByRole('table', { name: 'Your benchmarks' })).toContainText('Not enough games yet');
    await expectNoSeriousA11y(page);

    await page.keyboard.press('h');
    await expect(page.getByLabel('Hero')).toBeFocused();
    await page.getByLabel('Hero').selectOption({ label: 'Shadow Fiend' });
    await expect.poll(() => urls.some((u) => u.includes('hero_id=11'))).toBe(true);
    await page.getByLabel('Range').selectOption('10');
    await expect.poll(() => urls.some((u) => u.includes('last=10'))).toBe(true);
  });

  test('chart points are keyboard reachable and open the match', async ({ page }) => {
    await page.goto('/#/trends');
    const chart = page.getByRole('img', { name: /^LH@10/ });
    await chart.focus();
    await page.keyboard.press('ArrowRight');
    await expect(page.getByText(/LH@10 38\. Enter opens the match\./)).toBeAttached();
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(/#\/matches\/22$/);
  });

  test('empty state names the hero and count', async ({ page }) => {
    await fulfill(page, '**/api/heroes', heroes);
    await fulfill(page, '**/api/trends*', {
      hero_id: 2, last: 20, games: 1, required: 3, enough: false, points: [], medians: { lh10: null, gpm: null, deaths: null }, items: [],
    });
    await page.goto('/#/trends');
    await page.getByLabel('Hero').selectOption({ label: 'Axe' });
    await expect(page.getByRole('heading', { name: 'Not enough games yet' })).toBeVisible();
    await expect(page.getByText('Trends need at least 3 matches on a hero. You have 1 on Axe.')).toBeVisible();
    await expectNoSeriousA11y(page);
  });

  test('error state', async ({ page }) => {
    await fulfill(page, '**/api/trends*', { type: 'x', title: 'boom', status: 500 }, 500);
    await page.goto('/#/trends');
    await expect(page.getByRole('heading', { name: "Couldn't load your trends." })).toBeVisible();
  });
});
