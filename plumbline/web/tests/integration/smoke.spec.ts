/**
 * Integration smoke against a REAL Plumbline (API + built web app). Not part of the mock suite.
 *   PLUMBLINE_BASE_URL       web origin serving the app and proxying /api (default http://localhost:4173)
 *   PLUMBLINE_ADMIN_PASSWORD password for admin@plumbline.dev (required)
 *   PLUMBLINE_ACCESS_CODE    candidate access code for an OPEN sitting (default PLX-DEMO-0001)
 * Run: npm run test:integration
 */
import { expect, test } from '@playwright/test';

const password = process.env.PLUMBLINE_ADMIN_PASSWORD ?? '';
const accessCode = process.env.PLUMBLINE_ACCESS_CODE ?? 'PLX-DEMO-0001';

test.describe.configure({ mode: 'serial' });

test('staff: sign in, walk every screen, create a draft form and add an item', async ({ page }) => {
  expect(password, 'set PLUMBLINE_ADMIN_PASSWORD').not.toBe('');
  const apiErrors: string[] = [];
  page.on('response', (r) => {
    if (r.url().includes('/api/') && r.status() >= 500) apiErrors.push(`${r.status()} ${r.request().method()} ${r.url()}`);
  });

  // Sign-in
  await page.goto('/items');
  await expect(page).toHaveURL(/\/signin/);
  await page.getByLabel('Email').fill('admin@plumbline.dev');
  await page.getByLabel('Password').fill(password);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page).toHaveURL(/\/items$/);

  // Items: real bank rows, stats strip, editor
  const grid = page.getByRole('grid', { name: 'Item bank' });
  await expect(grid.getByRole('row', { name: /PL-\d{4}/ }).first()).toBeVisible();
  await expect(page.getByText(/^\d+ items?$/)).toBeVisible();
  await page.keyboard.press('j');
  await expect(page.getByRole('region', { name: 'Selected item statistics' }).getByRole('button', { name: /^p-value .*Explain$/ })).toBeVisible();
  await page.keyboard.press('Enter');
  const editor = page.getByRole('dialog', { name: /^PL-\d{4}$/ });
  await expect(editor.getByLabel('Stem')).not.toHaveValue('');
  await page.keyboard.press('Escape');

  // Forms: builder with live evaluation and a non-empty bank
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Forms' }).click();
  await expect(page).toHaveURL(/\/forms\/\d+$/);
  await expect(page.getByTestId('eval-pane').getByRole('button', { name: /Projected KR-20 \d\.\d\d\. Explain/ })).toBeVisible();
  await expect(page.getByTestId('bank-list').getByRole('option').first()).toBeVisible();

  // Write action: create a draft form, add the top bank item, confirm the autosave persisted it
  await page.getByRole('button', { name: /^Form: / }).click();
  await page.getByRole('menuitem', { name: 'New form' }).click();
  const name = `Smoke ${Date.now()}`;
  await page.getByLabel('Form name').fill(name);
  await page.getByRole('button', { name: 'Create draft' }).click();
  await expect(page.getByRole('heading', { name, level: 1 })).toBeVisible();
  await expect(page.getByText('This form has no items')).toBeVisible();
  await expect(page.getByTestId('bank-list').getByRole('option').first()).toBeVisible();
  const saved = page.waitForResponse((r) => r.request().method() === 'PATCH' && /\/api\/forms\/\d+$/.test(r.url()));
  await page.getByTestId('bank-list').focus();
  await page.keyboard.press('a');
  expect((await saved).status()).toBe(200);
  await expect(page.getByTestId('item-count')).toContainText('1 / 60');
  await expect(page.getByTestId('save-status')).toContainText('Saved');
  await page.reload();
  await expect(page.getByTestId('item-count')).toContainText('1 / 60');

  // Sittings: list, detail, roster with access codes
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Sittings' }).click();
  await expect(page).toHaveURL(/\/sittings\/\d+/);
  await expect(page.getByRole('meter', { name: 'Seats used' })).toBeVisible();
  await expect(page.getByRole('grid', { name: 'Candidate roster' }).getByText(/PLX-[0-9A-Z]{4}-[0-9A-Z]{4}/).first()).toBeVisible();
  await page.getByRole('tab', { name: 'Past' }).click();
  await expect(page.locator('[data-sitting]').first()).toBeVisible();

  // Results: KPIs, histogram, item analysis
  await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Results' }).click();
  await expect(page).toHaveURL(/\/results\/\d+/);
  const kpis = page.getByTestId('kpis');
  await expect(kpis.getByRole('button', { name: /^Candidates \d[\d,]*\. Explain$/ })).toBeVisible();
  await expect(kpis.getByRole('button', { name: /^KR-20 \d\.\d\d\. Explain$/ })).toBeVisible();
  await expect(page.getByRole('img', { name: /Score distribution/ })).toBeVisible();
  await expect(page.getByRole('grid', { name: 'Item analysis' }).getByRole('row', { name: /PL-\d{4}/ }).first()).toBeVisible();
  await kpis.getByRole('button', { name: 'Explain KR-20' }).click();
  await expect(page.getByRole('dialog', { name: 'Explain KR-20' }).getByText('Formula')).toBeVisible();

  expect(apiErrors, 'no 5xx from the API').toEqual([]);
});

test('candidate: redeem access code, start (or resume) and answer one item', async ({ browser, baseURL }) => {
  const context = await browser.newContext({ baseURL, viewport: { width: 1440, height: 900 } });
  const page = await context.newPage();
  await page.goto('/take');
  const question = page.getByTestId('question');
  if (!(await question.isVisible().catch(() => false))) {
    await page.getByRole('textbox', { name: 'Access code' }).fill(accessCode);
    await page.getByRole('button', { name: 'Continue' }).click();
    const start = page.getByRole('button', { name: 'Start exam' });
    await expect(start.or(question).or(page.getByRole('alert'))).toBeVisible();
    if (await page.getByRole('alert').isVisible()) throw new Error(`access code refused: ${await page.getByRole('alert').innerText()}`);
    if (await start.isVisible()) await start.click();
  }
  await expect(question).toBeVisible();
  await expect(page.getByTestId('timer')).toHaveText(/\d+:\d\d/);
  const save = page.waitForResponse((r) => r.request().method() === 'PUT' && r.url().includes('/api/delivery/attempt/responses/'));
  await page.keyboard.press('1');
  expect((await save).status()).toBe(200);
  await expect(question.getByRole('radio').first()).toBeChecked();
  // reload resumes on the server-side attempt
  await page.reload();
  await expect(page.getByTestId('question')).toBeVisible();
  await context.close();
});
