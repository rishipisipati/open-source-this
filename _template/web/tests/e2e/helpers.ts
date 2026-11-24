import { expect, type BrowserContext, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

export const COOKIE = '__APP_SLUG___session';

/**
 * Prism enforces the cookie security scheme but cannot set a real cookie, so tests that start
 * signed in add one directly (any value passes the mock).
 */
export async function withSession(context: BrowserContext, baseURL = 'http://localhost:5173') {
  await context.addCookies([{ name: COOKIE, value: 'e2e-mock', url: baseURL }]);
}

/** Fails on any serious/critical axe violation (WCAG 2.1 A + AA). Call once per screen and state. */
export async function expectNoSeriousA11y(page: Page, label = page.url()) {
  const results = await new AxeBuilder({ page: page as unknown as ConstructorParameters<typeof AxeBuilder>[0]['page'] })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
    .analyze();
  const bad = results.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  const summary = bad.map((v) => `${v.id} (${v.impact}): ${v.nodes.slice(0, 3).map((n) => n.target.join(' ')).join(' | ')}`);
  expect(summary, `axe serious/critical on ${label}`).toEqual([]);
}

/** A problem+json response for page.route(...).fulfill(). */
export function problem(status: number, detail: string) {
  return { status, contentType: 'application/problem+json', body: JSON.stringify({ type: 'about:blank', title: 'Error', status, detail }) };
}
