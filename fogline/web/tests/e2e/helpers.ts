import { expect, type BrowserContext, type Page, type Route } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

/**
 * Prism enforces the cookieAuth scheme: secured routes answer 401 unless a
 * `fogline_session` cookie is present (any value). Tests that start signed in set a dummy one.
 */
export async function signIn(context: BrowserContext, baseURL = 'http://127.0.0.1:5173') {
  await context.addCookies([{ name: 'fogline_session', value: 'e2e-mock-session', url: baseURL }]);
}

export function json(body: unknown, status = 200) {
  return { status, contentType: status >= 400 ? 'application/problem+json' : 'application/json', body: JSON.stringify(body) };
}

export async function fulfill(page: Page, pattern: string | RegExp, body: unknown | ((r: Route) => unknown), status = 200) {
  await page.route(pattern, (route) => route.fulfill(json(typeof body === 'function' ? (body as (r: Route) => unknown)(route) : body, status)));
}

/** axe scan: no serious or critical violations. */
export async function expectNoSeriousA11y(page: Page) {
  // @axe-core/playwright types its Page from playwright-core; the runtime object is the same.
  type AxePage = ConstructorParameters<typeof AxeBuilder>[0]['page'];
  const res = await new AxeBuilder({ page: page as unknown as AxePage }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'best-practice']).analyze();
  const bad = res.violations
    .filter((v) => v.impact === 'serious' || v.impact === 'critical')
    .map((v) => `${v.id} (${v.impact}): ${v.nodes.map((n) => n.target.join(' ') + ' -> ' + (n.any[0]?.message ?? '')).slice(0, 4).join(' | ')}`);
  expect(bad, bad.join('\n')).toEqual([]);
}

/** Fail on horizontal page overflow (the 390 px rule). */
export async function expectNoOverflow(page: Page) {
  const over = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
  expect(over).toBeLessThanOrEqual(0);
}
