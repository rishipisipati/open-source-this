import { expect, type Page } from '@playwright/test';

/** Ids from the openapi.yaml examples served by Prism. */
export const IDS = {
  contractors: '7c2d4e6f-8a9b-4c1d-8e2f-3a4b5c6d7e03',
  finance: '4d5e6f7a-8b9c-4d0e-9f1a-2b3c4d5e6f10',
};

/** Skip the form: the dev proxy's mock cookie is what a real login would set. */
export async function signedIn(page: Page, hash = '#/files'): Promise<void> {
  await page.context().addCookies([{ name: 'coffer_session', value: 'mock-session', url: 'http://127.0.0.1:5173' }]);
  await page.goto(`/${hash}`);
  await expect(page.getByRole('navigation', { name: 'Main' })).toBeVisible();
}
