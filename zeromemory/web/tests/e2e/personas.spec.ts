import { test, expect } from '@playwright/test';
import { expectNoSeriousA11y, seedLists, withSession } from './helpers';

test.beforeEach(async ({ page, context }) => {
  await withSession(context);
  await seedLists(page);
  await page.goto('/personas');
  await expect(page.getByRole('heading', { level: 1, name: 'Personas' })).toBeVisible();
  await expect(page.locator('tbody tr[data-row]')).toHaveCount(4);
});

test('create a vessel: validation, then saved', async ({ page }) => {
  await page.keyboard.press('n');
  const drawer = page.getByRole('dialog', { name: 'New vessel' });
  await expect(drawer).toBeVisible();
  await expect(drawer.getByRole('heading', { name: 'New vessel' })).toBeFocused();
  await drawer.getByRole('button', { name: /Save/ }).click();
  await expect(drawer.getByText('Give this vessel a name.')).toBeVisible();
  await expect(drawer.getByLabel('Name')).toHaveAttribute('aria-invalid', 'true');

  await drawer.getByLabel('Name').fill('Sister Lethe II');
  await drawer.getByLabel('System prompt').fill('You are calm. Reply in one sentence.');
  await expect(drawer.getByText(/36 \/ 4000 characters/)).toBeVisible();
  await drawer.getByLabel('Expressiveness').fill('0.3');
  await expect(drawer.getByLabel('Expressiveness')).toHaveAttribute('aria-valuetext', '30 percent');
  await expect(drawer.getByLabel('Model')).toHaveValue('llama3.1:8b');
  await expectNoSeriousA11y(page, 'persona drawer');
  const req = page.waitForRequest((r) => r.url().endsWith('/api/personas') && r.method() === 'POST');
  await page.keyboard.press('Control+s');
  const body = (await req).postDataJSON();
  expect(body).toMatchObject({ name: 'Sister Lethe II', system_prompt: 'You are calm. Reply in one sentence.', model: 'llama3.1:8b', voice_id: 2, expressiveness: 0.3 });
  await expect(page.getByTestId('toast').first()).toContainText('Vessel saved.');
  await expect(drawer).toBeHidden();
});

test('edit with the keyboard, discard confirm, then save', async ({ page }) => {
  const first = page.locator('tbody tr[data-row]').first();
  await first.focus();
  await page.keyboard.press('ArrowDown');
  const second = page.locator('tbody tr[data-row]').nth(1);
  await expect(second).toBeFocused();
  await page.keyboard.press('Enter');
  const drawer = page.getByRole('dialog', { name: 'Edit Night Shift' });
  await expect(drawer).toBeVisible();
  await drawer.getByLabel('Greeting').fill('Still awake?');
  await page.keyboard.press('Escape');
  const confirm = page.getByRole('dialog', { name: 'Discard changes?' });
  await expect(confirm).toBeVisible();
  await confirm.getByRole('button', { name: 'Keep editing' }).click();
  await expect(drawer).toBeVisible();
  const req = page.waitForRequest((r) => /\/api\/personas\/4$/.test(r.url()) && r.method() === 'PATCH');
  await drawer.getByRole('button', { name: /Save/ }).click();
  expect((await req).postDataJSON()).toMatchObject({ greeting: 'Still awake?' });
  await expect(page.getByTestId('toast').first()).toContainText('Vessel saved.');
  await expect(drawer).toBeHidden();
});

test('delete names the vessel and confirms', async ({ page }) => {
  await page.getByRole('row', { name: /Sister Lethe/ }).getByRole('button', { name: 'Edit' }).click();
  const drawer = page.getByRole('dialog', { name: 'Edit Sister Lethe' });
  await drawer.getByRole('button', { name: 'Delete' }).click();
  const confirm = page.getByRole('dialog', { name: 'Delete Sister Lethe?' });
  await expect(confirm).toContainText('This removes the persona and its settings. Calls are never stored, so nothing else is affected.');
  await expectNoSeriousA11y(page, 'delete confirm');
  await confirm.getByRole('button', { name: 'Keep' }).click();
  await expect(confirm).toBeHidden();
  await drawer.getByRole('button', { name: 'Delete' }).click();
  const del = page.waitForRequest((r) => /\/api\/personas\/2$/.test(r.url()) && r.method() === 'DELETE');
  await confirm.getByRole('button', { name: 'Delete' }).click();
  await del;
  await expect(page.getByTestId('toast').first()).toContainText('Vessel deleted.');
  await expect(page.locator('tbody tr[data-row]')).toHaveCount(3);
});

test('sort by header; t on a row starts a test call', async ({ page }) => {
  const name = page.getByRole('columnheader', { name: 'Name' });
  await expect(name).toHaveAttribute('aria-sort', 'ascending');
  await expect(page.locator('tbody tr[data-row]').first()).toContainText('Brother Null');
  await name.getByRole('button').click();
  await expect(page.locator('tbody tr[data-row]').first()).toContainText('The Examiner');
  await page.locator('tbody tr[data-row]').first().focus();
  await page.routeWebSocket(/\/api\/calls\/ws/, () => {});
  await page.keyboard.press('t');
  await expect(page).toHaveURL(/\/\?persona=3/);
  await expect(page.getByRole('heading', { level: 1, name: 'The Examiner' })).toBeVisible();
});

test('empty and error states', async ({ page }) => {
  await page.route('**/api/personas', (r) => r.fulfill({ json: { items: [] } }));
  await page.reload();
  await expect(page.getByText('No vessels yet')).toBeVisible();
  await expect(page.getByText('A vessel is a name, a voice and a way of speaking. Make the first one.')).toBeVisible();
  await page.unroute('**/api/personas');
  await page.route('**/api/personas', (r) => r.abort('failed'));
  await page.reload();
  await expect(page.getByRole('alert')).toContainText('Could not load vessels.');
  await expect(page.getByRole('button', { name: 'Try again' })).toBeVisible();
});
