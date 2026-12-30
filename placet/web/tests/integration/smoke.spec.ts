import { test, expect, type Page } from '@playwright/test';

// Smoke test against a REAL running stack (API + DB + SPA served same-origin).
// Env: SMOKE_BASE_URL (web origin serving the SPA and /api), SMOKE_EMAIL, SMOKE_PASSWORD.
const EMAIL = process.env.SMOKE_EMAIL ?? 'admin@placet.dev';
const PASSWORD = process.env.SMOKE_PASSWORD ?? 'placet-demo-2026';

// FRONTEND/REVIEW: one entry per screen: [nav link label or null to goto path, path, h1].
const ROUTES: [string | null, string, string][] = [
  [null, '/', 'Worklist'],
  ['Policies', '/policies', 'Policies'],
  ['Insights', '/insights', 'Insights'],
  ['Audit log', '/audit', 'Audit log'],
  ['Worklist', '/', 'Worklist'],
];

async function settled(page: Page) {
  await expect(page.locator('[aria-busy="true"]')).toHaveCount(0, { timeout: 15_000 });
  await expect(page.locator('[data-state="error"]:visible')).toHaveCount(0);
}

test('sign in, walk every screen, one write, sign out', async ({ page }) => {
  const pageErrors: string[] = [];
  page.on('pageerror', (e) => pageErrors.push(e.message));

  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await page.getByLabel('Email').fill(EMAIL);
  await page.getByLabel('Password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('button', { name: /Demo Admin|Account/ })).toBeVisible();

  for (const [nav, path, heading] of ROUTES) {
    if (nav) await page.getByRole('link', { name: nav, exact: true }).click();
    else await page.goto(path);
    await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
    await settled(page);
  }

  // ---------------------------------------------------------------- WRITE ACTION
  // Open the first open case, select text in its first document, press 1 (attach to criterion 1),
  // assert the API saved it (201), then Undo from the toast (DELETE 200) to leave the data as it was.
  await page.getByRole('radio', { name: /^Open/ }).click();
  const firstRow = page.locator('tbody tr[data-row]').first();
  await expect(firstRow).toBeVisible();
  await firstRow.focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/cases\/\d+$/);
  await expect(page.getByRole('tree', { name: 'Policy criteria' })).toBeVisible();
  await settled(page);
  const doc = page.getByTestId('document');
  const quote = await doc.evaluate((el) => {
    const t = el.textContent ?? '';
    const start = t.search(/\S/);
    const end = Math.min(t.length, start + 24);
    const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    const r = document.createRange();
    let pos = 0;
    for (let n = w.nextNode(); n; n = w.nextNode()) {
      const l = (n as Text).length;
      if (start >= pos && start <= pos + l) r.setStart(n, start - pos);
      if (end >= pos && end <= pos + l) {
        r.setEnd(n, end - pos);
        break;
      }
      pos += l;
    }
    getSelection()!.removeAllRanges();
    getSelection()!.addRange(r);
    el.dispatchEvent(new MouseEvent('mouseup', { bubbles: true }));
    return t.slice(start, end);
  });
  expect(quote.length).toBeGreaterThan(0);
  await expect(page.getByRole('menu', { name: 'Assign to criterion' })).toBeVisible();
  const saved = page.waitForResponse((r) => /\/api\/cases\/\d+\/evidence$/.test(r.url()) && r.request().method() === 'POST');
  await page.keyboard.press('1');
  expect((await saved).status()).toBe(201);
  const toast = page.getByTestId('toast').filter({ hasText: 'Evidence added to criterion 1' });
  await expect(toast).toBeVisible();
  const undone = page.waitForResponse((r) => /\/api\/cases\/\d+\/evidence\/\d+$/.test(r.url()) && r.request().method() === 'DELETE');
  await toast.getByRole('button', { name: 'Undo' }).click();
  expect((await undone).status()).toBe(200);
  // ----------------------------------------------------------------------------------------

  await page.getByRole('button', { name: /Demo Admin|Account/ }).click();
  const logout = page.waitForResponse((r) => r.url().endsWith('/api/auth/logout'));
  await page.getByRole('menuitem', { name: 'Sign out' }).click();
  expect((await logout).status()).toBe(204);
  await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
  await page.goto('/');
  await expect(page).toHaveURL(/\/sign-in/);

  expect(pageErrors).toEqual([]);
});
