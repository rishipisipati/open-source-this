import { test, expect } from './fixtures';
import type { Page, Request } from '@playwright/test';

const isReplay = (r: Request) => r.url().endsWith('/api/v1/rules/replay') && r.method() === 'POST';
type Body = { rules: { id: string; name: string; conditions: { field: string; op: string; value: number | boolean }[] }[] };

async function ready(page: Page) {
  await page.goto('/#/rules');
  await expect(page.getByRole('heading', { level: 1, name: /Sample approval/ })).toBeVisible();
  await expect(page.getByTestId('replay-compare')).toBeVisible();
}

test('editing a condition replays the unsaved draft and marks the change', async ({ authed: page }) => {
  await ready(page);
  await expect(page.getByText('233 of 412 matched')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Publish v8' })).toHaveAttribute('aria-disabled', 'true');

  const value = page.getByRole('group', { name: 'Proven sellers, condition 1' }).getByLabel('Value');
  const replay = page.waitForRequest((r) => isReplay(r) && (r.postDataJSON() as Body).rules[0]?.conditions[0]?.value === 150000);
  await value.fill('1,500');
  const body = (await replay).postDataJSON() as Body & { flip_filter: string };
  expect(body.flip_filter).toBe('all');
  await expect(page.getByTestId('draft-pill')).toHaveText('Draft v8, 1 change');
  await expect(page.getByText('was $1,000')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Publish v8' })).not.toHaveAttribute('aria-disabled', 'true');
  await expect(page.getByTestId('roi-delta')).toContainText('+0.21x');
  await expect(page.getByTestId('flip-list').getByText('@skinbyjun')).toBeVisible();

  // Flip filter re-queries the API.
  const filtered = page.waitForRequest((r) => isReplay(r) && r.postDataJSON()?.flip_filter === 'would_sell');
  await page.getByRole('radio', { name: 'Would sell' }).click();
  await filtered;

  // Undo the edit with Cmd/Ctrl+Z (outside a text field).
  await page.getByRole('heading', { name: 'Evaluated top to bottom, first match wins' }).click();
  await page.keyboard.press('ControlOrMeta+z');
  await expect(page.getByTestId('draft-pill')).toHaveCount(0);
});

test('add condition (c), add rule (n), reorder with Alt+Up and drag', async ({ authed: page }) => {
  await ready(page);
  await page.getByRole('heading', { name: 'Evaluated top to bottom, first match wins' }).click();

  let replay = page.waitForRequest((r) => isReplay(r) && (r.postDataJSON() as Body).rules[0]?.conditions.length === 2);
  await page.keyboard.press('c');
  await replay;
  await expect(page.getByRole('group', { name: 'Proven sellers, condition 2' })).toBeVisible();

  replay = page.waitForRequest((r) => isReplay(r) && (r.postDataJSON() as Body).rules.length === 2);
  await page.getByRole('heading', { name: 'Evaluated top to bottom, first match wins' }).click();
  await page.keyboard.press('n');
  await replay;
  const name = page.getByLabel('Rule 2 name');
  await expect(name).toBeFocused();
  await name.fill('Mid reach, posts reliably');

  replay = page.waitForRequest((r) => isReplay(r) && (r.postDataJSON() as Body).rules[0]?.name === 'Mid reach, posts reliably');
  await page.keyboard.press('Alt+ArrowUp');
  await replay;
  await expect(page.getByText('Moved rule 2 to position 1')).toBeAttached();

  replay = page.waitForRequest((r) => isReplay(r) && (r.postDataJSON() as Body).rules[0]?.name === 'Proven sellers');
  await page.getByTestId('rule-grip').nth(1).dragTo(page.getByTestId('rule-grip').nth(0));
  await replay;
});

test('publish flow saves the draft and publishes with a note', async ({ authed: page }) => {
  await ready(page);
  await page.getByRole('group', { name: 'Proven sellers, condition 1' }).getByLabel('Value').fill('1,200');
  await expect(page.getByTestId('draft-pill')).toBeVisible();
  await expect(page.getByTestId('replay-compare')).toBeVisible();
  await page.keyboard.press('ControlOrMeta+Enter');
  const dialog = page.getByRole('dialog', { name: 'Publish v8?' });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await dialog.getByRole('button', { name: 'Publish v8' }).click();
  await expect(dialog.getByText('Add a one-line change note.')).toBeVisible();
  await dialog.getByLabel('Change note').fill('Lower GMV floor to $1,200');
  const put = page.waitForRequest((r) => r.url().endsWith('/rules/draft') && r.method() === 'PUT');
  const pub = page.waitForRequest((r) => r.url().endsWith('/rules/publish'));
  await dialog.getByRole('button', { name: 'Publish v8' }).click();
  expect(((await put).postDataJSON() as Body).rules[0]?.conditions[0]?.value).toBe(120000);
  expect((await pub).postDataJSON()).toEqual({ revision: 3, note: 'Lower GMV floor to $1,200' });
  await expect(page.getByText(/^Published v\d+\. Live now\.$/)).toBeVisible();
});

test('replay failure keeps the draft and disables publish', async ({ authed: page }) => {
  await page.route('**/api/v1/rules/replay', (r) => r.fulfill({ status: 500, contentType: 'application/problem+json', body: '{"type":"x","title":"boom","status":500}' }));
  await page.goto('/#/rules');
  await expect(page.getByText('Replay failed. Your draft is safe. Retry')).toBeVisible();
  await expect(page.getByRole('button', { name: /^Publish/ })).toHaveAttribute('aria-disabled', 'true');
});

test('history lists versions with restore', async ({ authed: page }) => {
  await ready(page);
  await page.getByRole('heading', { name: 'Evaluated top to bottom, first match wins' }).click();
  await page.keyboard.press('h');
  const dialog = page.getByRole('dialog', { name: 'Rule history' });
  await expect(dialog.getByText('Raise follower floor to 20k')).toBeVisible();
  const put = page.waitForRequest((r) => r.url().endsWith('/rules/draft') && r.method() === 'PUT');
  await dialog.getByRole('button', { name: 'Restore as draft' }).click();
  await put;
  await expect(page.getByText(/^Restored v7 as a draft\.$/)).toBeVisible();
});

test('rules empty state copy', async ({ authed: page }) => {
  await page.route('**/api/v1/rules', (r) => r.fulfill({ json: { live: null, draft: null } }));
  await page.goto('/#/rules');
  await expect(page.getByText('No rules yet. Every request goes to your inbox. Add a first rule to auto-approve proven creators.')).toBeVisible();
});
