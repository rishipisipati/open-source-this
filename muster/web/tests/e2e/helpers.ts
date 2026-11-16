import AxeBuilder from '@axe-core/playwright';
import { expect, type BrowserContext, type Page } from '@playwright/test';
import { buildFleet } from '../fixtures/fleet';

/** Prism checks only that the session cookie is present. */
export async function signIn(context: BrowserContext, baseURL: string) {
  await context.addCookies([{ name: 'muster_session', value: 'e2e', url: baseURL }]);
}

/** Replace Prism's one-device fleet with a deterministic 240-device fleet. */
export async function useBigFleet(page: Page) {
  const { snapshot, clients } = buildFleet();
  await page.route('**/api/fleet', (r) => r.fulfill({ json: snapshot }));
  await page.route('**/api/clients', (r) => r.fulfill({ json: clients }));
  return snapshot;
}

export async function expectNoSeriousA11y(page: Page, name: string) {
  const res = await new AxeBuilder({ page: page as unknown as ConstructorParameters<typeof AxeBuilder>[0]['page'] }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze();
  const bad = res.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  const report = bad.map((v) => `${v.id} (${v.impact}): ${v.help}\n  ${v.nodes.slice(0, 12).map((n) => n.target.join(' ')).join('\n  ')}`).join('\n');
  expect(bad, `${name} axe violations:\n${report}`).toEqual([]);
}
