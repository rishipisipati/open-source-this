import { expect, type BrowserContext, type Page } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

export const COOKIE = 'zeromemory_session';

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

// ---- Fixtures for screens (Prism returns one example per list; these give the four seed vessels). ----
const T = '2026-11-20T09:12:00Z';
export const PERSONAS = [
  { id: 1, name: 'Brother Null', tagline: 'Warm host, unhurried', greeting: 'Welcome.', system_prompt: 'You are Brother Null, a warm host.', model: 'sim', temperature: 0.8, expressiveness: 0.5, voice_id: 2, voice_name: 'Warm', created_at: T, updated_at: T },
  { id: 2, name: 'Sister Lethe', tagline: 'Calm listener', greeting: 'I am here.', system_prompt: 'You are Sister Lethe.', model: 'sim', temperature: 0.6, expressiveness: 0.3, voice_id: 1, voice_name: 'Hushed', created_at: T, updated_at: T },
  { id: 3, name: 'The Examiner', tagline: 'Socratic questioner', greeting: 'Why?', system_prompt: 'You ask questions.', model: 'sim', temperature: 0.7, expressiveness: 0.4, voice_id: 3, voice_name: 'Bright', created_at: T, updated_at: T },
  { id: 4, name: 'Night Shift', tagline: 'Late-night radio host', greeting: 'Still up?', system_prompt: 'You host late radio.', model: 'sim', temperature: 1.0, expressiveness: 0.8, voice_id: 4, voice_name: 'Fervent', created_at: T, updated_at: T },
];
const voice = (id: number, name: string, kind: 'builtin' | 'cloned', ex: number) => ({
  id,
  name,
  kind,
  params: { exaggeration: ex, cfg_weight: 0.5 },
  conditioned_by: kind === 'cloned' ? 'sim' : null,
  clip_duration_ms: kind === 'cloned' ? 18000 : null,
  is_fallback: name === 'Warm',
  persona_count: 1,
  created_at: T,
});
export const VOICES = [voice(1, 'Hushed', 'builtin', 0.3), voice(2, 'Warm', 'builtin', 0.5), voice(3, 'Bright', 'builtin', 0.7), voice(4, 'Fervent', 'builtin', 0.9), voice(9, 'Warm clone', 'cloned', 0.5)];

/** Serve the four seed vessels and five voices instead of Prism's single examples. */
export async function seedLists(page: Page) {
  await page.route('**/api/personas', (r) =>
    r.request().method() === 'GET' ? r.fulfill({ json: { items: PERSONAS } }) : r.fallback(),
  );
  await page.route('**/api/voices', (r) => (r.request().method() === 'GET' ? r.fulfill({ json: { items: VOICES } }) : r.fallback()));
}

/** A PCM16 mono WAV of `seconds` (a quiet tone). */
export function wav(seconds: number, rate = 16000): Buffer {
  const n = Math.round(seconds * rate);
  const b = Buffer.alloc(44 + n * 2);
  b.write('RIFF', 0);
  b.writeUInt32LE(36 + n * 2, 4);
  b.write('WAVE', 8);
  b.write('fmt ', 12);
  b.writeUInt32LE(16, 16);
  b.writeUInt16LE(1, 20);
  b.writeUInt16LE(1, 22);
  b.writeUInt32LE(rate, 24);
  b.writeUInt32LE(rate * 2, 28);
  b.writeUInt16LE(2, 32);
  b.writeUInt16LE(16, 34);
  b.write('data', 36);
  b.writeUInt32LE(n * 2, 40);
  for (let i = 0; i < n; i++) b.writeInt16LE(Math.round(Math.sin((2 * Math.PI * 330 * i) / rate) * 3000), 44 + i * 2);
  return b;
}
