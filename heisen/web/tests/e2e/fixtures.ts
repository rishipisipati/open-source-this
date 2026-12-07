import { test as base, expect, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

/** Prism checks that the session cookie is present; any value passes. */
export const test = base.extend<{ authed: Page }>({
  authed: async ({ page, baseURL }, use) => {
    await page.context().addCookies([{ name: 'heisen_session', value: 'e2e', url: baseURL! }]);
    await use(page);
  },
});
export { expect };

export async function setTheme(page: Page, theme: 'light' | 'dark') {
  await page.addInitScript((t) => localStorage.setItem('heisen-theme', t), theme);
}

export async function axe(page: Page, label: string) {
  const r = await new AxeBuilder({
    page: page as unknown as ConstructorParameters<typeof AxeBuilder>[0]['page'],
  })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
    .analyze();
  const bad = r.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  const msg = bad
    .map(
      (v) =>
        `${label}: ${v.id} (${v.impact}) ${v.help}\n  ${v.nodes
          .slice(0, 3)
          .map((n) => n.target.join(' '))
          .join('\n  ')}`,
    )
    .join('\n');
  expect(bad, msg).toEqual([]);
}

const problem = (status: number, title: string) => ({
  type: 'about:blank',
  title,
  status,
  detail: title,
  request_id: 'e2e-req-1',
});
export async function failApi(page: Page, pattern: string | RegExp, status = 503) {
  await page.route(pattern, (r) =>
    r.fulfill({
      status,
      contentType: 'application/problem+json',
      body: JSON.stringify(problem(status, 'Unavailable')),
    }),
  );
}
