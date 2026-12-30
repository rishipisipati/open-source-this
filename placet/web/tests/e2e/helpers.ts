import { expect, type BrowserContext, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

export const COOKIE = 'placet_session';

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

/** Select `text` inside the case document pane (as a mouse drag would) and release the mouse. */
export async function selectInDocument(page: Page, text: string) {
  await page.getByTestId('document').evaluate((el, t) => {
    const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
    const full = el.textContent ?? '';
    const start = full.indexOf(t);
    if (start < 0) throw new Error(`text not in document: ${t}`);
    const end = start + t.length;
    const r = document.createRange();
    let pos = 0;
    for (let n = w.nextNode(); n; n = w.nextNode()) {
      const l = (n as Text).length;
      if (start >= pos && start <= pos + l) r.setStart(n, start - pos);
      if (end >= pos && end <= pos + l) {
        r.setEnd(n, end - pos);
        break;
      }
      pos += l;
    }
    const sel = getSelection()!;
    sel.removeAllRanges();
    sel.addRange(r);
    el.dispatchEvent(new MouseEvent('mouseup', { bubbles: true }));
  }, text);
}

/** Fetch the mock's response for a URL and patch it before the page sees it. */
export async function patchJson(page: Page, glob: string | RegExp, patch: (j: Record<string, unknown>) => void, method = 'GET') {
  await page.route(glob, async (route) => {
    if (route.request().method() !== method) return route.fallback();
    const res = await route.fetch();
    const j = (await res.json()) as Record<string, unknown>;
    patch(j);
    await route.fulfill({ response: res, json: j });
  });
}
