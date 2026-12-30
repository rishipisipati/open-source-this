import { test, expect } from '@playwright/test';
import { patchJson, withSession } from './helpers';

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

test('shows API figures, the override table and a chart with a table view', async ({ page }) => {
  await page.goto('/insights');
  await expect(page.getByRole('heading', { level: 1, name: 'Insights' })).toBeVisible();
  await expect(page.getByText('93.8%')).toBeVisible();
  await expect(page.getByText('45 of 48 decided requests', { exact: false })).toBeVisible();
  await expect(page.getByText('40.4%')).toBeVisible();
  const row = page.getByRole('row', { name: /Progressive neurological deficit documented/ });
  await expect(row).toContainText('35.3%');
  const chart = page.getByRole('img', { name: /Weekly median turnaround/ });
  await expect(chart).toBeVisible();
  await page.getByRole('button', { name: 'Show as table' }).click();
  await expect(page.getByRole('table', { name: 'Median turnaround by week' })).toContainText('2d');

  const ninety = page.waitForRequest((r) => r.url().includes('/api/insights') && r.url().includes('days=90'));
  await page.getByRole('radio', { name: '90 days' }).click();
  await ninety;
});

test('empty period and too-few rates', async ({ page }) => {
  await patchJson(page, /\/api\/insights/, (j) => {
    j.decided_total = 0;
  });
  await page.goto('/insights');
  await expect(page.getByText('No decisions in this period. Choose 90 days or decide a case.')).toBeVisible();
  await page.unrouteAll();
  await patchJson(page, /\/api\/insights/, (j) => {
    (j.override_rates as { rate_bp: number | null }[])[0]!.rate_bp = null;
  });
  await page.reload();
  await expect(page.getByRole('row', { name: /Progressive neurological/ })).toContainText('Too few to rate');
});
