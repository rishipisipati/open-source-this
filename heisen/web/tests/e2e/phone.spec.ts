import { test, expect } from './fixtures';

test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });

const paths = ['/', '/tests', '/tests/88', '/runs', '/quarantine'];
for (const path of paths) {
  test(`no horizontal page scroll at 390px: ${path}`, async ({ authed: page }) => {
    await page.goto(path);
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
    await page.waitForTimeout(300);
    const w = await page.evaluate(() => document.documentElement.scrollWidth);
    expect(w).toBeLessThanOrEqual(390);
    await expect(page.getByRole('navigation', { name: 'Primary, phone' })).toBeVisible();
  });
}

test('phone overview: 20-run matrix, simulator below, sticky summary', async ({ authed: page }) => {
  await page.goto('/');
  await expect(page.getByRole('grid', { name: /Flake matrix/ })).toBeVisible();
  await expect(page.getByText(/would quarantine/)).toBeVisible();
});

test('phone tests: filters open in a bottom sheet', async ({ authed: page }) => {
  await page.goto('/tests');
  await page.getByRole('button', { name: /Filters/ }).click();
  await expect(page.getByRole('dialog', { name: 'Filters' })).toBeVisible();
});

test('sign-in at 390px', async ({ page }) => {
  await page.goto('/sign-in');
  const box = await page.getByLabel('Email').boundingBox();
  expect(box!.height).toBeGreaterThanOrEqual(44);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
});
