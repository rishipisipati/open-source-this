import { expect, type BrowserContext, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

/**
 * Prism enforces the `ullage_session` cookie security scheme but cannot set a real cookie,
 * so tests that start signed in add one directly.
 */
export async function withSession(context: BrowserContext, baseURL = 'http://localhost:5173') {
  await context.addCookies([{ name: 'ullage_session', value: 'e2e-mock', url: baseURL }]);
}

export async function expectNoSeriousA11y(page: Page, label: string) {
  const results = await new AxeBuilder({ page: page as unknown as ConstructorParameters<typeof AxeBuilder>[0]['page'] }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  const bad = results.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  const summary = bad.map((v) => `${v.id} (${v.impact}): ${v.nodes.slice(0, 3).map((n) => n.target.join(' ')).join(' | ')}`);
  expect(summary, `axe serious/critical on ${label}`).toEqual([]);
}

export function problem(status: number, detail: string) {
  return { status, contentType: 'application/problem+json', body: JSON.stringify({ type: 'about:blank', title: 'Error', status, detail }) };
}
