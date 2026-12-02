import { test as base, expect, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

/** Prism only checks that a seedline_session cookie is present; a real login sets it server-side. */
export async function addSession(page: Page): Promise<void> {
  const url = new URL(test.info().project.use.baseURL ?? 'http://127.0.0.1:5179');
  await page.context().addCookies([{ name: 'seedline_session', value: 'mock', domain: url.hostname, path: '/', httpOnly: true }]);
}

export const test = base.extend<{ authed: Page }>({
  authed: async ({ page }, use) => {
    await addSession(page);
    await use(page);
  },
});

export async function setTheme(page: Page, theme: 'light' | 'dark'): Promise<void> {
  await page.addInitScript((t) => {
    try {
      localStorage.setItem('seedline.theme', t);
    } catch {
      /* ignore */
    }
  }, theme);
}

export async function seriousViolations(page: Page) {
  // @axe-core/playwright may resolve a different playwright-core; the runtime Page is compatible.
  const results = await new AxeBuilder({ page: page as unknown as ConstructorParameters<typeof AxeBuilder>[0]['page'] }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  return results.violations
    .filter((v) => v.impact === 'serious' || v.impact === 'critical')
    .map((v) => ({ id: v.id, impact: v.impact, help: v.help, nodes: v.nodes.slice(0, 3).map((n) => n.target.join(' ')) }));
}

export function problem(status: number, title: string) {
  return { status, contentType: 'application/problem+json', body: JSON.stringify({ type: 'urn:seedline:problem:test', title, status }) };
}

export { expect };
