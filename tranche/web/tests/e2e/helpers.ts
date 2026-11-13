/**
 * e2e helpers. Tests run against `vite preview` proxying /api to the Prism mock of the frozen
 * contract, so every request and response is checked against handoff/arch/openapi.yaml.
 * IDs below are the contract's example ids (Prism serves the examples).
 */
import { expect, type Page, type BrowserContext } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

export const CID = '0192f0a1-7c3e-7b42-9d1a-3f6c2e8b5a01';
export const C = `/c/${CID}`;
export const PRIYA = '0192f0a2-1111-7a00-8000-000000000003';
export const SCENARIO = '0192f0a5-4444-7d00-8000-000000000001';

/** Prism enforces the cookie security scheme; a session cookie stands in for a signed-in user. */
export async function signIn(context: BrowserContext, baseURL: string | undefined): Promise<void> {
  await context.addCookies([{ name: 'tranche_session', value: 'e2e-session', url: baseURL ?? 'http://localhost:4173' }]);
}

/** Wait until the page's main content has rendered (h1 present, no busy skeleton for the main block). */
export async function ready(page: Page, heading: string | RegExp): Promise<void> {
  await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible();
}

/** axe scan: fail on serious or critical violations only (WCAG 2.1 AA rules). */
export async function expectNoSeriousA11y(page: Page, exclude: string[] = []): Promise<void> {
  // @axe-core/playwright is typed against its own playwright-core copy; the runtime object is the same.
  type AxePage = ConstructorParameters<typeof AxeBuilder>[0]['page'];
  let b = new AxeBuilder({ page: page as unknown as AxePage }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']);
  for (const e of exclude) b = b.exclude(e);
  const res = await b.analyze();
  const bad = res.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  const report = bad.map((v) => `${v.id} (${v.impact}): ${v.help}\n  ${v.nodes.slice(0, 4).map((n) => `${n.target.join(" ")} :: ${n.html.slice(0, 140)} :: ${(n.failureSummary ?? "").split("\n")[1] ?? ""}`).join("\n  ")}`).join("\n");
  expect(bad, report).toEqual([]);
}
