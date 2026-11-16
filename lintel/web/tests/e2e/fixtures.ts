import { test as base, expect, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

export const POLICY = '01930a6e-0000-7000-8000-0000000000c1';

/**
 * Prism returns static examples and never sets cookies. Simulate the server session:
 * signed-in tests carry a dummy `lintel_session` cookie (Prism only checks presence).
 */
export const test = base.extend<{ authed: Page }>({
  authed: async ({ page, context, baseURL }, use) => {
    await context.addCookies([{ name: 'lintel_session', value: 'test', url: baseURL! }]);
    await use(page);
  },
});
export { expect };

export async function axe(page: Page, label: string) {
  // @axe-core/playwright is typed against its own playwright-core copy; the runtime Page is compatible.
  const r = await new AxeBuilder({ page: page as unknown as ConstructorParameters<typeof AxeBuilder>[0]['page'] }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  const bad = r.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  const msg = bad.map((v) => `${label}: [${v.impact}] ${v.id} ${v.help}\n  ${v.nodes.slice(0, 6).map((n) => n.target.join(' ') + ' :: ' + (n.failureSummary ?? '').replace(/\s+/g, ' ').slice(0, 160)).join('\n  ')}`).join('\n');
  expect(msg).toBe('');
}
