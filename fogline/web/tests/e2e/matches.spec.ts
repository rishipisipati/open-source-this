import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, fulfill, signIn } from './helpers';
import { heroes, matchList } from '../fixtures/data';

test.describe('Matches', () => {
  test.beforeEach(async ({ context }) => signIn(context));

  test('renders the mock list; j/k and Enter open the review', async ({ page }) => {
    await page.goto('/#/matches');
    const table = page.getByRole('table', { name: 'Recorded matches' });
    await expect(table).toContainText('Shadow Fiend');
    await expect(page.getByText('30 matches')).toBeVisible();
    const rows = table.locator('tbody tr');
    await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
    await expect(rows.first()).toContainText('41:12');
    await expect(rows.first()).toContainText('9 / 7 / 11');
    await expectNoSeriousA11y(page);

    await page.keyboard.press('j');
    await page.keyboard.press('k');
    await expect(rows.first()).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(/#\/matches\/30$/);
  });

  test('keyboard cursor, filters and delete confirm on a longer list', async ({ page }) => {
    await fulfill(page, '**/api/heroes', heroes);
    const requests: string[] = [];
    await page.route('**/api/matches?*', (route) => {
      requests.push(route.request().url());
      const url = new URL(route.request().url());
      const list = matchList();
      const result = url.searchParams.get('result');
      const items = result ? list.items.filter((m) => m.result === result) : list.items;
      return route.fulfill({ status: 200, contentType: 'application/json', body: JSON.stringify({ ...list, total: items.length, items }) });
    });
    await page.goto('/#/matches');
    const rows = page.getByRole('table', { name: 'Recorded matches' }).locator('tbody tr');
    await expect(rows).toHaveCount(12);

    await page.keyboard.press('j');
    await page.keyboard.press('j');
    await expect(rows.nth(2)).toHaveAttribute('aria-selected', 'true');
    await expect(rows.nth(0)).toHaveAttribute('aria-selected', 'false');
    await page.keyboard.press('k');
    await expect(rows.nth(1)).toHaveAttribute('aria-selected', 'true');

    await page.keyboard.press('w');
    await expect(page.getByRole('radio', { name: 'Wins' })).toHaveAttribute('aria-checked', 'true');
    await expect.poll(() => requests.some((u) => u.includes('result=win'))).toBe(true);
    await expect(page.getByRole('button', { name: 'Clear filters' })).toBeVisible();
    await page.keyboard.press('w');
    await expect(page.getByRole('radio', { name: 'All' })).toHaveAttribute('aria-checked', 'true');

    await page.keyboard.press('/');
    await expect(page.getByLabel('Hero')).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(page.getByLabel('Hero')).not.toBeFocused();

    // Sorting by header click.
    await page.getByRole('button', { name: 'Duration' }).click();
    await expect.poll(() => requests.some((u) => u.includes('sort=duration'))).toBe(true);

    // x opens the delete confirm with Cancel focused; Esc closes it.
    await page.keyboard.press('x');
    const dialog = page.getByRole('dialog', { name: 'Delete this match?' });
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText("and its moments will be removed. This can't be undone.");
    await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
    await expectNoSeriousA11y(page);
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
  });

  test('row menu deletes a match through the API', async ({ page }) => {
    await page.goto('/#/matches');
    await page.getByRole('button', { name: /Actions for the Shadow Fiend game/ }).click();
    await page.getByRole('menuitem', { name: 'Delete match' }).click();
    const dialog = page.getByRole('dialog', { name: 'Delete this match?' });
    await expect(dialog).toContainText('The Shadow Fiend game from Nov 21 (41:12)');
    const del = page.waitForRequest((r) => r.method() === 'DELETE' && r.url().endsWith('/api/matches/30'));
    await dialog.getByRole('button', { name: 'Delete match' }).click();
    await del;
    await expect(page.getByRole('status').filter({ hasText: 'Match deleted' })).toBeVisible();
  });

  test('empty and error states', async ({ page }) => {
    await fulfill(page, '**/api/matches?*', { total: 0, limit: 500, offset: 0, items: [] });
    await page.goto('/#/matches');
    await expect(page.getByRole('heading', { name: 'No matches yet' })).toBeVisible();
    await expect(page.getByText('Play a game with the Fogline config installed, or run a simulated match from Setup.')).toBeVisible();
    await expect(page.getByRole('link', { name: 'Open setup' })).toBeVisible();
    await expectNoSeriousA11y(page);

    await page.keyboard.press('l');
    await expect(page.getByRole('heading', { name: 'No matches fit these filters.' })).toBeVisible();

    await page.unroute('**/api/matches?*');
    await fulfill(page, '**/api/matches?*', { type: 'x', title: 'boom', status: 500 }, 500);
    await page.getByRole('button', { name: 'Clear filters' }).first().click();
    await expect(page.getByRole('heading', { name: "Couldn't load your matches." })).toBeVisible();
    await page.unroute('**/api/matches?*');
    await page.getByRole('button', { name: 'Try again' }).click();
    await expect(page.getByRole('table', { name: 'Recorded matches' })).toContainText('Shadow Fiend');
  });

  test('global shortcuts and help', async ({ page }) => {
    await page.goto('/#/matches');
    await expect(page.getByRole('table', { name: 'Recorded matches' })).toBeVisible();
    await page.keyboard.press('g');
    await page.keyboard.press('s');
    await expect(page).toHaveURL(/#\/setup$/);
    await expect(page.getByRole('link', { name: 'Setup' })).toHaveAttribute('aria-current', 'page');
    await page.keyboard.press('?');
    await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeVisible();
    await page.keyboard.press('Escape');
    await page.keyboard.press('g');
    await page.keyboard.press('m');
    await expect(page).toHaveURL(/#\/matches$/);
  });
});
