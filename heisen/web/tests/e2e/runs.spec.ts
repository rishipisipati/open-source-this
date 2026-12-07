import { test, expect, failApi } from './fixtures';

test('runs list opens the run drawer and returns focus', async ({ authed: page }) => {
  await page.goto('/runs');
  const row = page.getByRole('row', { name: /Run 9d03e7b on feat\/coupons/ });
  await expect(row).toBeVisible();
  await page.keyboard.press('j');
  await expect(row).toBeFocused();
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: 'Run 9d03e7b' });
  await expect(drawer).toContainText('applies coupon after cart refresh');
  await expect(drawer).toContainText('Attempt 2');
  await page.keyboard.press('Escape');
  await expect(drawer).toHaveCount(0);
  await expect(row).toBeFocused();
});

test('empty state teaches ingest: token, curl and GitHub Actions', async ({ authed: page }) => {
  await page.route('**/api/v1/projects/*/runs?*', (r) =>
    r.fulfill({ json: { total: 0, next_offset: null, items: [] } }),
  );
  await page.goto('/runs');
  await expect(page.getByText('No runs yet. Send your first JUnit report.')).toBeVisible();
  await expect(page.locator('#snip')).toContainText('X-Heisen-Run-Id: $GITHUB_RUN_ID');
  await expect(page.locator('#snip')).toContainText(
    '-H "Content-Type: application/xml" --data-binary @junit.xml',
  );
  await page.getByRole('tab', { name: 'GitHub Actions' }).click();
  await expect(page.locator('#snip')).toContainText(
    'X-Heisen-Branch: ${{ github.head_ref || github.ref_name }}',
  );
  await expect(page.locator('#snip')).toContainText('/api/v1/projects/acme-monorepo/runs');
  await page.getByRole('button', { name: 'Create ingest token' }).click();
  await expect(page.getByLabel('Ingest token')).toContainText('hsn_');
  await expect(page.getByText('Shown once. Store it as a CI secret')).toBeVisible();
  await expect(page.getByText('Waiting for the first run…')).toBeVisible();
});

test('runs and run drawer error states', async ({ authed: page }) => {
  await failApi(page, '**/api/v1/projects/*/runs?*');
  await page.goto('/runs');
  await expect(page.getByText("Couldn't load runs.")).toBeVisible();
  await page.unroute('**/api/v1/projects/*/runs?*');
  await failApi(page, /\/runs\/\d+$/);
  await page.getByRole('button', { name: 'Retry' }).click();
  await page.getByRole('row', { name: /Run 9d03e7b/ }).click();
  await expect(page.getByRole('dialog')).toContainText("Couldn't load this run.");
});
