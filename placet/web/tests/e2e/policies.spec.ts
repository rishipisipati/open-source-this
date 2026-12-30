import { test, expect, type Page } from '@playwright/test';
import { expectNoSeriousA11y, patchJson, withSession } from './helpers';

test.beforeEach(async ({ context }) => {
  await withSession(context);
});

/** The mock's policy has no draft; give it one (a copy of the published tree). */
async function withDraft(page: Page, canEdit = true) {
  await patchJson(page, '**/api/policies/1', (j) => {
    const pub = j.published as Record<string, unknown>;
    j.can_edit = canEdit;
    j.draft = { ...pub, id: 14, version: 4, state: 'draft', revision: 2, published_at: null };
  });
}

test('published policy without a draft: read-only tree and Create draft', async ({ page }) => {
  await page.goto('/policies');
  await expect(page.getByRole('heading', { level: 1, name: 'Policies' })).toBeVisible();
  await expect(page.getByText('Sample policy for demonstration, not clinical guidance')).toBeVisible();
  await expect(page.getByRole('tree')).toContainText('Physical therapy for 6 weeks or more');
  await expect(page.getByText('Create a draft to edit and see which cases change.')).toBeVisible();
  const post = page.waitForRequest((r) => r.url().endsWith('/api/policies/1/draft') && r.method() === 'POST');
  await page.getByRole('button', { name: 'Create draft' }).click();
  await post;
});

test('editing a draft replays it live, then save and publish', async ({ page }) => {
  await withDraft(page);
  await page.goto('/policies?id=1');
  const replayRegion = page.getByRole('complementary', { name: 'Replay' });
  await expect(replayRegion.getByRole('status')).toHaveText('3 of 41 cases change');
  await expectNoSeriousA11y(page, 'policy draft editor');

  const replay = page.waitForRequest((r) => r.url().endsWith('/draft/replay'));
  await page.getByLabel('At least').fill('8');
  const body = (await replay).postDataJSON();
  expect(body.tree.children[0].matcher).toMatchObject({ kind: 'duration', min: 8, unit: 'weeks' });
  await expect(page.getByText('Unsaved changes. Save the draft before publishing.')).toBeVisible();

  // invalid input pauses the replay and explains why
  await page.getByLabel('At least').fill('');
  await expect(page.getByText('Enter a number of weeks.')).toBeVisible();
  await page.getByLabel('At least').fill('8');

  const t = replayRegion.getByRole('button', { name: '3 from Ready to approve to Needs review' });
  await t.click();
  await expect(t).toHaveAttribute('aria-expanded', 'true');
  await expect(replayRegion.getByRole('link', { name: 'M-482913' })).toHaveAttribute('href', '/cases/1042');

  const put = page.waitForRequest((r) => r.url().endsWith('/api/policies/1/draft') && r.method() === 'PUT');
  await page.keyboard.press('Control+s');
  expect((await put).postDataJSON()).toMatchObject({ revision: 2, tree: { children: [{ matcher: { min: 8 } }] } });
  await expect(page.getByTestId('toast').filter({ hasText: 'Draft saved' })).toBeVisible();

  await page.getByRole('button', { name: 'Publish version' }).click();
  const dlg = page.getByRole('dialog', { name: 'Publish version 4?' });
  await expect(dlg).toContainText('14 open cases will use it from now on. Decided cases keep their version.');
  const pub = page.waitForRequest((r) => r.url().endsWith('/draft/publish'));
  await dlg.getByRole('button', { name: 'Publish version' }).click();
  expect((await pub).postDataJSON()).toEqual({ revision: 2 });
  await expect(page.getByTestId('toast').filter({ hasText: 'Version 4 published' })).toBeVisible();
});

test('tree editing: add, reorder with Alt+arrows, remove; delete draft dialog keeps focus rules', async ({ page }) => {
  await withDraft(page);
  await page.goto('/policies?id=1');
  await expect(page.getByLabel('Criterion text')).toHaveCount(1);
  await page.getByRole('button', { name: 'Add criterion' }).last().click();
  await expect(page.getByLabel('Criterion text')).toHaveCount(2);
  await expect(page.getByText('Enter the criterion text.')).toBeVisible();
  await expect(page.getByText('Fix the highlighted fields to run the replay.')).toBeVisible();
  await page.getByLabel('Criterion text').nth(1).fill('Red flag symptoms');
  await page.getByLabel('Phrases').nth(1).fill('saddle anesthesia, foot drop');
  await page.getByLabel('Phrases').nth(1).blur();
  await page.getByLabel('Criterion text').nth(1).press('Alt+ArrowUp');
  await expect(page.getByLabel('Criterion text').first()).toHaveValue('Red flag symptoms');
  await page.getByRole('button', { name: 'Remove' }).first().click();
  await expect(page.getByLabel('Criterion text')).toHaveCount(1);

  const del = page.getByRole('button', { name: 'Delete draft' });
  await del.click();
  const dlg = page.getByRole('dialog', { name: 'Delete draft?' });
  await expect(dlg).toHaveAttribute('aria-modal', 'true');
  await page.keyboard.press('Escape');
  await expect(dlg).toBeHidden();
  await expect(del).toBeFocused();
  await del.click();
  const req = page.waitForRequest((r) => r.url().endsWith('/api/policies/1/draft') && r.method() === 'DELETE');
  await dlg.getByRole('button', { name: 'Delete draft' }).click();
  await req;
});

test('nurses see a read-only policy', async ({ page }) => {
  await withDraft(page, false);
  await page.goto('/policies?id=1');
  await expect(page.getByText('Read only. Physicians and admins edit policies.')).toBeVisible();
  await expect(page.getByRole('button', { name: /Create draft|Save draft|Publish version/ })).toHaveCount(0);
});
