import { test, expect } from '@playwright/test';
import { signedIn } from './helpers';

test('toggling a rule previews its impact; Discard and Save', async ({ page }) => {
  await signedIn(page, '#/policy');
  const cell = page.getByRole('switch', { name: /Confidential, AI agents: Allow/ });
  await expect(cell).toHaveAttribute('aria-checked', 'true');
  const req = page.waitForRequest((r) => r.url().endsWith('/api/reach/preview'));
  await cell.click();
  expect((await req).postDataJSON()).toEqual({ changes: [{ op: 'label_rule', label: 'confidential', agent_access: 'block' }] });
  const bar = page.getByRole('region', { name: 'Pending rule changes' });
  await expect(bar.getByTestId('pending-list')).toContainText('Confidential: block agents. 412 files become reachable for 7 agents.');
  await page.keyboard.press('Escape');
  await expect(bar).toBeHidden();
  await page.getByRole('switch', { name: /Confidential, AI agents/ }).click();
  await expect(bar.getByTestId('pending-list')).toContainText('412 files');
  await page.keyboard.press('Control+s');
  await expect(page.getByText('Saved Confidential rule')).toBeVisible();
});

test('sources card scans now and reports the result', async ({ page }) => {
  await signedIn(page, '#/policy');
  await expect(page.getByText('Fernhill bucket')).toBeVisible();
  await expect(page.getByText(/Scanned .*: 12 added, 3 changed, 1 removed/)).toBeVisible();
  await page.getByRole('button', { name: /Scan now/ }).click();
  await expect(page.getByText('Scan finished: 12 added, 3 changed, 1 removed')).toBeVisible({ timeout: 8000 });
});
