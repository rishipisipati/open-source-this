/**
 * Smoke test against a REAL Cairn API (run by the lead, not part of the mock suite):
 *   CAIRN_API_PROXY=http://localhost:8080 npx vite preview --port 4173 &
 *   SMOKE_BASE_URL=http://localhost:4173 npm run test:smoke
 * Uses only the seeded demo users; never depends on seeded names (picks the first rows).
 */
import { expect, test, type Page } from '@playwright/test';

const PASSWORD = 'cairn-demo-2026';
test.describe.configure({ mode: 'serial' });

async function signIn(page: Page, email: string): Promise<void> {
  await page.goto('/sign-in');
  await page.getByLabel('Email').fill(email);
  await page.getByLabel('Password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page).toHaveURL(/\/classes\/[0-9a-f-]+/, { timeout: 15_000 });
}

async function signOut(page: Page): Promise<void> {
  await page.getByRole('navigation', { name: 'Main' }).getByRole('button', { name: 'Sign out' }).click();
  await expect(page).toHaveURL(/\/sign-in/);
}

function isoInDays(days: number): string {
  const d = new Date(Date.now() + days * 86_400_000);
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

test('teacher: overview → student → simulated + live probe → result → goal → item bank → settings (read-only)', async ({ page }) => {
  await signIn(page, 'teacher@cairn.test');

  // Class overview
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  await expect(page.getByRole('group', { name: 'Tier distribution' })).toBeVisible();
  const rows = page.getByRole('grid', { name: /Roster/ }).locator('tbody tr');
  await expect(rows.first()).toBeVisible();
  // a student with a screening result (needed for a goal baseline)
  const tested = rows.filter({ hasNot: page.getByText('Not tested', { exact: true }) }).first();
  await tested.locator('td').first().click();
  await expect(page).toHaveURL(/\/students\/[0-9a-f-]+$/);
  const studentUrl = page.url();

  // Student
  await expect(page.getByRole('group', { name: /Growth chart/ })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Decision rule' }).getByRole('status')).toBeVisible();
  await expect(page.getByRole('region', { name: 'Test history' })).toBeVisible();

  // Simulated probe to completion (does not count toward norms or decisions)
  await page.getByRole('button', { name: /Start probe/ }).click();
  await expect(page.getByRole('heading', { name: /^Ready, / })).toBeVisible();
  await page.getByRole('button', { name: 'Start simulated test' }).click();
  await expect(page).toHaveURL(/\/test\/[0-9a-f-]+\?sim=1/);
  const panel = page.getByRole('complementary', { name: 'Ability trace' });
  await expect(panel).toBeVisible();
  const run = panel.getByRole('button', { name: /^Run/ });
  if ((await run.getAttribute('aria-disabled')) === 'true') {
    // resumed a session with live answers: restart it
    await panel.getByRole('button', { name: /Reset/ }).click();
    await expect(run).not.toHaveAttribute('aria-disabled', 'true');
  }
  await panel.getByRole('slider', { name: 'True ability' }).fill('0.4');
  await panel.getByRole('button', { name: /^Step/ }).click();
  await expect(panel.getByRole('list', { name: 'Step annotations' }).getByRole('listitem').first()).toContainText('#1');
  await panel.getByRole('radio', { name: 'Instant' }).click();
  await run.click();
  await expect(page.getByRole('heading', { name: 'All done. Great work.' })).toBeVisible({ timeout: 30_000 });
  await expect(panel.getByText(/^Stopped at item \d+/)).toBeVisible();
  await panel.getByRole('button', { name: 'See result' }).click();
  await expect(page).toHaveURL(/\/results\/[0-9a-f-]+/);
  await expect(page.getByTestId('result-cs')).toHaveText(/^\d{3}$/);
  await expect(page.getByRole('slider', { name: 'Replay item' })).toBeVisible();

  // Live probe answered from the keyboard until the engine stops (6-12 items)
  await page.goto(studentUrl);
  await page.getByRole('button', { name: /Start probe/ }).click();
  await expect(page.getByRole('heading', { name: /^Ready, / })).toBeVisible();
  await page.keyboard.press('Enter');
  const done = page.getByRole('heading', { name: 'All done. Great work.' });
  const qLabel = page.locator('header').getByText(/^Question \d+$/);
  for (let i = 0; i < 40 && !(await done.isVisible()); i++) {
    await expect(page.getByRole('radiogroup').or(done)).toBeVisible({ timeout: 15_000 });
    if (await done.isVisible()) break;
    const before = await qLabel.textContent();
    await page.keyboard.press(String((i % 4) + 1));
    await page.keyboard.press('Enter');
    await expect(async () => {
      expect((await done.isVisible()) || (await qLabel.textContent()) !== before).toBe(true);
    }).toPass({ timeout: 15_000 });
  }
  await expect(done).toBeVisible();
  await page.getByRole('button', { name: /Finish/ }).click();
  await expect(page.getByTestId('result-cs')).toHaveText(/^\d{3}$/);

  // Goal
  await page.goto(studentUrl);
  const goal = page.getByRole('region', { name: 'Goal' });
  const baselineText = (await goal.getByText(/^Baseline \d+/).textContent()) ?? '';
  const baseline = Number(/Baseline (\d+)/.exec(baselineText)?.[1] ?? '500');
  await goal.getByLabel('Target CS').fill(String(Math.min(900, baseline + 25)));
  await goal.getByLabel('End date').fill(isoInDays(84));
  await goal.getByRole('button', { name: 'Save goal' }).click();
  await expect(page.getByText('Goal saved.')).toBeVisible();

  // Item bank
  await page.getByRole('link', { name: 'Item bank' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Item bank' })).toBeVisible();
  await expect(page.getByRole('img', { name: /Difficulty histogram/ })).toBeVisible();
  const items = page.getByRole('grid', { name: 'Items' }).locator('tbody tr[data-row]');
  await expect(items.first()).toBeVisible();
  await items.first().click();
  const drawer = page.getByRole('dialog');
  await expect(drawer.getByText('Answer', { exact: true })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('button', { name: 'Generate more' })).toHaveAttribute('aria-disabled', 'true');

  // Settings: read-only for teachers
  await page.getByRole('link', { name: 'Settings' }).click();
  await expect(page.getByText('Only admins can change these.')).toBeVisible();
  await page.getByRole('tab', { name: 'Tier cuts' }).click();
  await expect(page.getByRole('spinbutton').first()).toHaveAttribute('readonly', '');
  await signOut(page);
});

test('admin: settings tier-cut live preview (no save)', async ({ page }) => {
  await signIn(page, 'admin@cairn.test');
  await page.getByRole('link', { name: 'Settings' }).click();
  await expect(page.getByRole('button', { name: 'Restore defaults' })).toBeVisible();
  await page.getByRole('tab', { name: 'Tier cuts' }).click();
  const onTrack = page.getByLabel(/On Track minimum percentile/).first();
  const watch = page.getByLabel(/Watch minimum percentile/).first();
  const current = Number(await onTrack.inputValue());
  const w = Number(await watch.inputValue());
  await onTrack.fill(String(current + 5 <= 99 ? current + 5 : Math.max(w + 1, current - 5)));
  await expect(page.getByTestId('cut-preview')).toContainText(/If saved: \d+ students? move tier \(\d+ up, \d+ down\)/, { timeout: 10_000 });
  await page.getByRole('button', { name: 'Discard' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Discard changes' }).click();
  await expect(onTrack).toHaveValue(String(current));
  await expect(page.getByRole('button', { name: 'Generate more' })).toHaveCount(0);
  await page.getByRole('link', { name: 'Item bank' }).click();
  await expect(page.getByRole('button', { name: 'Generate more' })).not.toHaveAttribute('aria-disabled', 'true');
  await signOut(page);
});
