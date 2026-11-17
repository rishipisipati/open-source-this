import { test as base, expect, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

/** IDs from the openapi.yaml examples that Prism serves. */
export const IDS = {
  classId: '0193a6c2-2000-7a10-8000-000000000204',
  studentId: '0193a6c2-4000-7a10-8000-000000000031',
  sessionId: '0193a6c2-5000-7a10-8000-000000000900',
  item: '0193a6c2-8000-7a10-8000-000000000101',
} as const;

/** Prism enforces the cookie security scheme; the real API sets this cookie on login. */
export async function signInCookie(page: Page): Promise<void> {
  await page.context().addCookies([{ name: 'cairn_session', value: 'mock-session', domain: 'localhost', path: '/' }]);
}

export const test = base.extend<{ authed: Page }>({
  authed: async ({ page }, use) => {
    await signInCookie(page);
    await use(page);
  },
});
export { expect };

/** Fail on serious or critical axe violations. */
export async function expectNoSeriousA11y(page: Page, label: string): Promise<void> {
  const res = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  const bad = res.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  const summary = bad.map((v) => `${v.id} (${v.impact}): ${v.nodes.map((n) => n.target.join(' ')).slice(0, 3).join(' | ')}`).join('\n');
  expect(bad, `${label}: ${summary}`).toEqual([]);
}
