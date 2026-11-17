import { expect, expectNoSeriousA11y, IDS, test } from './fixtures';

test('axe: sign-in', async ({ page }) => {
  await page.goto('/sign-in');
  await expect(page.getByRole('button', { name: 'Sign in' })).toBeVisible();
  await expectNoSeriousA11y(page, 'sign-in');
});

const screens: [string, string, string][] = [
  ['class overview', `/classes/${IDS.classId}`, 'Room 204'],
  ['student', `/students/${IDS.studentId}`, 'Maya Okafor'],
  ['result', `/results/${IDS.sessionId}`, 'Screening, Winter'],
  ['item bank', '/items', 'Item bank'],
  ['settings', '/settings', 'Settings'],
  ['test pre-start', `/test/new?student=${IDS.studentId}&kind=probe`, 'Ready, Maya?'],
];
for (const [name, url, h1] of screens) {
  test(`axe: ${name}`, async ({ authed: page }) => {
    await page.goto(url);
    await expect(page.getByRole('heading', { level: 1, name: h1 })).toBeVisible();
    await expectNoSeriousA11y(page, name);
  });
}

test('axe: test session with trace panel open', async ({ authed: page }) => {
  await page.goto(`/test/${IDS.sessionId}`);
  await expect(page.getByRole('radiogroup')).toBeVisible();
  await page.keyboard.press('2');
  await page.keyboard.press('t');
  await expect(page.getByRole('complementary', { name: 'Ability trace' }).getByRole('listitem')).toHaveCount(1);
  await expectNoSeriousA11y(page, 'test + trace');
});

test('axe: item drawer, settings tier cuts, dark mode', async ({ authed: page }) => {
  await page.goto('/items');
  await page.getByRole('grid', { name: 'Items' }).locator('tbody tr[data-row]').first().click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await expect(page.getByRole('dialog').getByText('Answer', { exact: true })).toBeVisible();
  await expectNoSeriousA11y(page, 'item drawer');
  await page.goto('/settings');
  await page.getByRole('tab', { name: 'Tier cuts' }).click();
  await expectNoSeriousA11y(page, 'settings tier cuts');
  await page.getByRole('radio', { name: 'Dark theme' }).click();
  await expect(page.locator('html')).toHaveClass(/dark/);
  await page.goto(`/students/${IDS.studentId}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Maya Okafor' })).toBeVisible();
  await expectNoSeriousA11y(page, 'student dark');
});
