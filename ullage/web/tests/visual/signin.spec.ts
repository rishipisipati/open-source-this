import { test } from '@playwright/test';

test('signin shot', async ({ page }) => {
  await page.route('**/api/auth/me', (r) => r.fulfill({ status: 401, contentType: 'application/problem+json', body: '{"type":"x","title":"Not signed in","status":401}' }));
  await page.goto('/inventory');
  await page.waitForTimeout(500);
  await page.screenshot({ path: `${process.env.SHOT_DIR ?? 'test-results/screens'}/signin.png` });
});
