import AxeBuilder from '@axe-core/playwright';
import { expect, type BrowserContext, type Page } from '@playwright/test';

/** Prism only checks that the cookie exists; the real API sets it on login / code redeem. */
export async function asStaff(context: BrowserContext, baseURL: string): Promise<void> {
  await context.addCookies([{ name: 'pl_session', value: 'e2e', url: baseURL }]);
}
export async function asCandidate(context: BrowserContext, baseURL: string): Promise<void> {
  await context.addCookies([{ name: 'pl_attempt', value: 'e2e', url: baseURL }]);
}

/** Fails on serious or critical axe violations (WCAG 2.2 A/AA). */
export async function expectAccessible(page: Page, label: string): Promise<void> {
  await page.waitForTimeout(250); // let transitions settle
  const r = await new AxeBuilder({ page: page as never }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']).analyze();
  const bad = r.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  const summary = bad.map((v) => `${v.id} (${v.impact}): ${v.nodes.slice(0, 3).map((n) => n.target.join(' ')).join(' | ')}`);
  expect(summary, `axe on ${label}`).toEqual([]);
}

export const toast = (page: Page) => page.getByTestId('toast');
