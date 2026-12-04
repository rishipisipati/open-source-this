import { expect, test } from '@playwright/test';
import { asStaff, expectAccessible, toast } from './helpers';

test.beforeEach(async ({ context, baseURL }) => asStaff(context, baseURL!));

test('results: KPI tiles with explain, histogram, item table, detail drawer, send to review', async ({ page }) => {
  await page.goto('/results');
  await expect(page).toHaveURL(/\/results\/\d+$/);
  const kpis = page.getByTestId('kpis');
  await expect(kpis.getByRole('button', { name: 'KR-20 0.87. Explain' })).toBeVisible();
  await expect(kpis.getByRole('button', { name: /Pass rate .*%. Explain/ })).toBeVisible();
  await expect(page.getByRole('img', { name: /Score distribution from 0 to 60\. Cut score 42/ })).toBeVisible();
  await expectAccessible(page, 'results');

  await kpis.getByRole('button', { name: 'Explain KR-20' }).click();
  const panel = page.getByRole('dialog', { name: 'Explain KR-20' });
  await expect(panel.getByText('KR20 = k/(k-1) * (1 - sum(p_i * q_i) / sd^2)')).toBeVisible();
  await page.keyboard.press('Escape');

  const table = page.getByRole('grid', { name: 'Item analysis' });
  await expect(table.getByRole('row', { name: /PL-0142/ })).toBeVisible();
  await page.keyboard.press('j');
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: /PL-0142/ });
  await expect(drawer.getByText('Distractor analysis')).toBeVisible();
  await expect(drawer.getByText('Grant storage admin on the project')).toBeVisible();
  await drawer.getByRole('button', { name: /Possible miskey: .* Explain/ }).click();
  await expect(page.getByRole('dialog', { name: 'Explain Possible miskey' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(drawer).toBeVisible();
  await expectAccessible(page, 'result item drawer');
  await drawer.getByRole('heading', { name: 'Distractor analysis' }).click();
  await page.keyboard.press('s');
  await expect(drawer.getByLabel('Comment for reviewers')).toHaveValue(/Flagged in Form A results: Possible miskey\./);
  const tr = page.waitForRequest((r) => r.url().endsWith('/api/items/142/transitions'));
  await drawer.getByRole('region', { name: 'Send to review' }).getByRole('button', { name: 'Send to review' }).click();
  expect(JSON.parse((await tr).postData() ?? '{}')).toMatchObject({ to: 'in_review', version: 5 });
  await expect(toast(page).filter({ hasText: /Item PL-0142 sent to review\. Its status is now/ })).toBeVisible();
});

test('results empty states', async ({ page }) => {
  await page.route('**/api/forms?status=published', (r) => r.fulfill({ status: 200, contentType: 'application/json', body: '[]' }));
  await page.goto('/results');
  await expect(page.getByText('No results yet')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Go to Forms' })).toBeVisible();
});

test('results with no attempts and with errors', async ({ page }) => {
  await page.route('**/api/forms/1/results*', async (r) => {
    const res = await r.fetch();
    const j = await res.json();
    j.kpis.n.value = 0;
    await r.fulfill({ response: res, json: j });
  });
  await page.goto('/results/1');
  await expect(page.getByText('No submitted attempts')).toBeVisible();
  await page.unrouteAll();
  await page.route('**/api/forms/1/results*', (r) => r.fulfill({ status: 500, body: '{}' }));
  await page.reload();
  await expect(page.getByText('Could not load results')).toBeVisible();
});
