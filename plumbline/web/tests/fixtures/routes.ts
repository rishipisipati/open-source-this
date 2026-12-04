import type { Page } from '@playwright/test';
import * as rich from './rich';

/** Serve the rich fixture for builder endpoints; everything else falls through to Prism. */
export async function useRichBuilder(page: Page): Promise<void> {
  const json = (body: unknown) => ({ status: 200, contentType: 'application/json', body: JSON.stringify(body) });
  await page.route('**/api/blueprint', (r) => r.fulfill(json(rich.blueprint)));
  await page.route(/\/api\/forms(\?.*)?$/, (r) => (r.request().method() === 'GET' ? r.fulfill(json(rich.forms)) : r.fallback()));
  await page.route('**/api/forms/2', (r) => (r.request().method() === 'GET' ? r.fulfill(json(rich.form)) : r.fulfill(json({ ...rich.form, version: rich.form.version + 1 }))));
  await page.route('**/api/forms/3', (r) => (r.request().method() === 'GET' ? r.fulfill(json(rich.blankForm)) : r.fulfill(json({ ...rich.blankForm, version: 5 }))));
  await page.route('**/api/forms/evaluate', (r) => r.fulfill(json(rich.evaluation)));
  await page.route(/\/api\/items\?/, (r) => r.fulfill(json({ items: rich.bankItems, total: 187 })));
}
