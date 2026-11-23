import { test, expect } from '@playwright/test';
import { signedIn } from './helpers';

test('console runs a query as the agent, shows withheld counts and the receipt', async ({ page }) => {
  await signedIn(page, '#/agents');
  await expect(page.getByRole('option', { name: /Support assistant/ })).toBeVisible();
  await expect(page.getByText('Run a query to see what this agent can reach.', { exact: false })).toBeVisible();
  await page.keyboard.press('/');
  await expect(page.getByRole('textbox', { name: 'Query' })).toBeFocused();
  await page.keyboard.type('refund policy');
  await page.keyboard.press('Control+Enter');
  const results = page.getByRole('list').filter({ hasText: 'refunds.md' });
  await expect(results).toBeVisible();
  await expect(page.getByText('refund policy', { exact: true }).locator('xpath=self::mark')).toBeVisible();
  await expect(page.getByRole('button', { name: '5 label blocks agents' })).toBeVisible();
  await expect(page.getByRole('button', { name: '12 outside agent scope' })).toBeVisible();
  await page.getByRole('button', { name: /Receipt #r_9f0a/ }).click();
  const drawer = page.getByRole('dialog', { name: 'Receipt #r_1b2c' });
  await expect(drawer).toBeVisible();
  await expect(drawer.getByText('/Public/Support/refunds.md')).toBeVisible();
  await expect(drawer.getByText('Outside agent scope')).toBeVisible();
});

test('receipts tab and token API snippet', async ({ page }) => {
  await signedIn(page, '#/agents');
  await page.getByRole('tab', { name: 'Receipts' }).click();
  await expect(page.getByRole('grid', { name: 'Receipts' }).getByText('“refund policy”')).toBeVisible();
  await page.getByRole('tab', { name: 'Token API' }).click();
  await expect(page.getByTestId('curl-snippet')).toContainText("curl -X POST 'http://localhost:8080/api/agent-api/search'");
  await expect(page.getByTestId('curl-snippet')).toContainText('Authorization: Bearer $COFFER_TOKEN');
});

test('create agent shows the one-time token', async ({ page }) => {
  // The Prism example for /principals is a group; serve a person for the owner picker (kind=person).
  await page.route('**/api/principals?kind=person*', (r) =>
    r.fulfill({ json: { principals: [{ id: '4a5b6c7d-8e9f-4a0b-9c1d-2e3f4a5b6c19', kind: 'user', name: 'Priya Raman', email: 'priya@fernhill.example' }] } }),
  );
  await signedIn(page, '#/agents');
  await page.getByRole('option', { name: /Support assistant/ }).waitFor();
  await page.keyboard.press('n');
  const modal = page.getByRole('dialog', { name: 'Create agent' });
  await modal.getByLabel('Name').fill('Board prep');
  await modal.getByRole('combobox', { name: 'Owner' }).fill('P');
  await modal.getByRole('option', { name: /Priya Raman/ }).click();
  await modal.getByRole('checkbox').first().check();
  await modal.getByRole('button', { name: 'Create agent' }).click();
  await expect(page.getByText('Copy this token now. Coffer stores only a hash.')).toBeVisible();
  await expect(page.getByTestId('agent-token')).toHaveText('cfr_Vb81_9fK2mQ7xT4pLw8vN3cR6sK0dF5hJ2bY');
});
