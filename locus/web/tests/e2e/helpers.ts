import { expect, type BrowserContext, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

export const COOKIE = 'locus_session';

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

export const GRAPH = '/g/12';
export const SLUG = 'k3Vq9TzR1mXa0bLc';

/** Re-send matching requests to Prism asking for a specific documented status (Prefer: code=NNN). */
export async function preferStatus(page: Page, url: string | RegExp, code: number, method?: string) {
  await page.route(url, (route) => {
    if (method && route.request().method() !== method) return route.fallback();
    return route.continue({ headers: { ...route.request().headers(), prefer: `code=${code}` } });
  });
}

/** Collect POST /api/evaluate request bodies as they are sent. */
export function trackEvaluate(page: Page) {
  const bodies: { expressions: { id: string; text: string }[]; viewport: Record<string, number> }[] = [];
  page.on('request', (r) => {
    if (r.url().endsWith('/api/evaluate') && r.method() === 'POST') bodies.push(r.postDataJSON());
  });
  return bodies;
}

/** Number of canvas pixels clearly in the blue curve-1 hue (light theme): proof the canvas drew geometry. */
export async function curvePixels(page: Page): Promise<number> {
  return page.locator('[data-testid="graph-canvas"] canvas').first().evaluate((c: HTMLCanvasElement) => {
    const ctx = c.getContext('2d');
    if (!ctx) return 0;
    const d = ctx.getImageData(0, 0, c.width, c.height).data;
    let n = 0;
    for (let i = 0; i < d.length; i += 4) if (d[i + 2]! > 150 && d[i + 2]! - d[i]! > 80 && d[i + 1]! < 140) n++;
    return n;
  });
}

/** Open the workspace on the mock graph and wait for the first evaluation to land. */
export async function openWorkspace(page: Page, context: BrowserContext) {
  await withSession(context);
  const first = page.waitForResponse((r) => r.url().endsWith('/api/evaluate'));
  await page.goto(GRAPH);
  await first;
  await expect(page.getByTestId('graph-description')).toHaveText(/\S/);
}

type Profile = { mode: 'view' | 'explore'; disabled: string[] };

/** Serve GET /api/public/graphs/{slug} from Prism with a different assessment profile. */
export async function withProfile(page: Page, profile: Profile) {
  await page.route(/\/api\/public\/graphs\/[^/]+$/, async (route) => {
    const res = await route.fetch();
    const body = await res.json();
    await route.fulfill({ response: res, json: { ...body, profile } });
  });
}

/**
 * A stand-in for POST /api/public/graphs/{slug}/evaluate that answers for the ids actually sent
 * (Prism's static example only knows e1/v1). It does no math: the slider row reports a slider,
 * rows containing "~" come back as disabled_feature (like the real engine with regressions off),
 * every other row gets a short straight segment. The bodies it saw are returned for assertions.
 */
export async function fakePublicEval(page: Page) {
  const seen: { expressions: { id: string; text: string }[] }[] = [];
  await page.route(/\/api\/public\/graphs\/[^/]+\/evaluate$/, async (route) => {
    const req = route.request().postDataJSON();
    seen.push(req);
    const results = req.expressions.map((e: { id: string; text: string }) => {
      const base = { id: e.id, latex: '', polylines: [], points: [], fills: [], pois: [] };
      if (e.text.includes('~'))
        return { ...base, kind: 'error', error: { code: 'disabled_feature', start: 0, end: e.text.length, message: 'Regressions are turned off for this link.' } };
      if (e.id === 'e1') return { ...base, kind: 'variable', latex: e.text, slider: { name: 'a', value: 2, min: -5, max: 5, step: 0.1 } };
      return { ...base, kind: 'explicit', latex: e.text, polylines: [[-5, -1, 5, 1]] };
    });
    await route.fulfill({ json: { results, description: 'A test graph.', elapsed_ms: 1, truncated: false } });
  });
  return seen;
}
