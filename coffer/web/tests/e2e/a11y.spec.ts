import { test, expect, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import { signedIn, IDS } from './helpers';

async function scan(page: Page) {
  const r = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  const bad = r.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  expect(bad.map((v) => `${v.id}: ${v.help} (${v.nodes.map((n) => n.target.join(' ')).slice(0, 3).join(', ')})`)).toEqual([]);
}

for (const theme of ['light', 'dark'] as const) {
  test.describe(`axe (${theme})`, () => {
    test.use({ colorScheme: theme });

    test('sign-in', async ({ page }) => {
      await page.goto('/');
      await expect(page.getByRole('heading', { name: 'Sign in' })).toBeVisible();
      await scan(page);
    });

    test('files with drawer', async ({ page }) => {
      await signedIn(page);
      await page.getByRole('row', { name: /vendor-list\.csv/ }).click();
      await expect(page.getByRole('dialog', { name: 'q3-close.csv' }).getByText('# Onboarding checklist')).toBeVisible();
      await scan(page);
    });

    test('reach with map and trace', async ({ page }) => {
      await signedIn(page, `#/reach?p=${IDS.contractors}`);
      await page.getByRole('gridcell', { name: /^Finance/ }).click();
      await expect(page.getByText('Confidential blocks external guests')).toBeVisible();
      await scan(page);
    });

    test('reach grant preview', async ({ page }) => {
      await signedIn(page, `#/reach?p=${IDS.contractors}`);
      await page.getByRole('option', { name: /Contractors/ }).focus();
      await page.keyboard.press('Space');
      await page.getByRole('gridcell', { name: /^Finance/ }).focus();
      await page.keyboard.press('Enter');
      await expect(page.getByTestId('impact-total')).toBeVisible();
      await scan(page);
    });

    test('agents console', async ({ page }) => {
      await signedIn(page, '#/agents');
      await page.getByRole('textbox', { name: 'Query' }).fill('refund policy');
      await page.getByRole('button', { name: /Run as/ }).click();
      await expect(page.getByRole('link', { name: 'refunds.md' })).toBeVisible();
      await scan(page);
    });

    test('audit', async ({ page }) => {
      await signedIn(page, '#/audit');
      await expect(page.getByRole('grid', { name: 'Audit events' })).toBeVisible();
      await scan(page);
    });

    test('policy with pending change', async ({ page }) => {
      await signedIn(page, '#/policy');
      await page.getByRole('switch', { name: /Confidential, AI agents/ }).click();
      await expect(page.getByTestId('pending-list')).toContainText('412');
      await scan(page);
    });
  });
}
