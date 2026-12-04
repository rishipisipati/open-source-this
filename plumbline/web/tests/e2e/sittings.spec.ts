import { expect, test } from '@playwright/test';
import { asStaff, expectAccessible, toast } from './helpers';

test.beforeEach(async ({ context, baseURL }) => asStaff(context, baseURL!));

test('sittings list, detail, roster, add / remove candidate, simulate, edit', async ({ page }) => {
  await page.goto('/sittings');
  await expect(page).toHaveURL(/\/sittings\/7$/);
  await expect(page.getByRole('heading', { name: 'December window', level: 2 })).toBeVisible();
  await expect(page.getByRole('meter', { name: 'Seats used' })).toHaveAttribute('aria-valuemax', '40');
  const roster = page.getByRole('grid', { name: 'Candidate roster' });
  await expect(roster.getByRole('row', { name: /Dana Whitfield/ })).toContainText('PLX-7K2M-9QD4');
  await expect(roster.getByText('1.5x time')).toBeVisible();
  await expectAccessible(page, 'sittings');

  // add candidate with n
  await page.keyboard.press('n');
  const add = page.getByRole('dialog', { name: 'Add candidate' });
  await add.getByLabel('Name').fill('Sam Ortiz');
  await add.getByLabel('Email').fill('not-an-email');
  await add.getByRole('button', { name: 'Add candidate' }).click();
  await expect(add.getByText('Enter a valid email address.')).toBeVisible();
  await add.getByLabel('Email').fill('sam.ortiz@example.org');
  await add.getByLabel('Time accommodation').selectOption('1.5');
  await expectAccessible(page, 'add candidate drawer');
  await add.getByRole('button', { name: 'Add candidate' }).click();
  await expect(toast(page).filter({ hasText: /Candidate added\. Access code PLX-/ })).toBeVisible();

  // remove with keyboard: focus roster row, x opens the modal with the safe button focused
  await roster.getByRole('row', { name: /Dana Whitfield/ }).first().click();
  await page.keyboard.press('x');
  const modal = page.getByRole('alertdialog', { name: 'Remove Dana Whitfield?' });
  await expect(modal).toContainText('Their access code stops working immediately.');
  await expect(modal.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await modal.getByRole('button', { name: 'Remove candidate' }).click();
  await expect(toast(page).filter({ hasText: /Dana Whitfield removed/ })).toBeVisible();

  // simulate
  await page.getByRole('button', { name: 'Simulate candidates' }).click();
  const sim = page.getByRole('alertdialog', { name: 'Simulate candidates' });
  await sim.getByLabel('Candidates').fill('400');
  await sim.getByRole('button', { name: /Simulate 400 candidates/ }).click();
  await expect(toast(page).filter({ hasText: /Simulated \d+ candidates\. Results are ready\./ })).toBeVisible();

  // edit sitting (PATCH)
  await page.getByRole('button', { name: 'Edit sitting' }).click();
  const drawer = page.getByRole('dialog', { name: 'Edit sitting' });
  await expect(drawer.getByLabel('Name')).toHaveValue('December window');
  await drawer.getByLabel('Seats').fill('45');
  const patch = page.waitForRequest((r) => r.method() === 'PATCH' && r.url().endsWith('/api/sittings/7'));
  await drawer.getByRole('button', { name: 'Save sitting' }).click();
  expect(JSON.parse((await patch).postData() ?? '{}')).toMatchObject({ capacity: 45 });
  await expect(toast(page).filter({ hasText: /Sitting .* saved\./ })).toBeVisible();
});

test('new sitting drawer validates and posts', async ({ page }) => {
  await page.goto('/sittings/7');
  await page.getByRole('button', { name: 'New sitting' }).click();
  const drawer = page.getByRole('dialog', { name: 'New sitting' });
  await drawer.getByRole('button', { name: 'Schedule sitting' }).click();
  await expect(drawer.getByText('Name the sitting.')).toBeVisible();
  await drawer.getByLabel('Name').fill('January window');
  await drawer.getByLabel('Published form').selectOption({ index: 1 });
  const post = page.waitForRequest((r) => r.method() === 'POST' && r.url().endsWith('/api/sittings'));
  await drawer.getByRole('button', { name: 'Schedule sitting' }).click();
  expect(JSON.parse((await post).postData() ?? '{}')).toMatchObject({ name: 'January window', capacity: 40, duration_minutes: 90 });
  await expect(toast(page).filter({ hasText: /scheduled\./ })).toBeVisible();
});

test('sittings empty and error states', async ({ page }) => {
  await page.route('**/api/sittings?when=upcoming', (r) => r.fulfill({ status: 200, contentType: 'application/json', body: '[]' }));
  await page.goto('/sittings');
  await expect(page.getByText('No sittings scheduled')).toBeVisible();
  await page.route('**/api/sittings?when=past', (r) => r.fulfill({ status: 500, body: '{}' }));
  await page.getByRole('tab', { name: 'Past' }).click();
  await expect(page.getByText('Could not load sittings')).toBeVisible();
});
