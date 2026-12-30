// The built app contains no storage, network or inline-style code paths (spec: "a lint rule or
// test that fails if those APIs appear"). ESLint covers src/; this covers what actually ships.
import { execFileSync } from 'node:child_process';
import { readFileSync, readdirSync } from 'node:fs';
import { expect, test } from '@playwright/test';

const dist = new URL('../dist/', import.meta.url);

test('dist passes the privacy check', () => {
  const out = execFileSync('node', [new URL('../scripts/check-dist.mjs', import.meta.url).pathname], { encoding: 'utf8' });
  expect(out).toContain('check-dist: ok');
});

test('no storage API, service worker or style attribute in shipped code', () => {
  const assets = readdirSync(new URL('assets/', dist)).filter((f) => f.endsWith('.js'));
  const banned = /\b(localStorage|sessionStorage|indexedDB|serviceWorker|document\.cookie|caches\.open|getDirectory)\b/;
  for (const f of assets) {
    const text = readFileSync(new URL(`assets/${f}`, dist), 'utf8');
    expect(banned.exec(text)?.[0] ?? null, f).toBeNull();
    expect(/setAttribute\(\s*["']style/.test(text), f).toBe(false);
  }
  const html = readFileSync(new URL('index.html', dist), 'utf8');
  expect(/\sstyle\s*=/.test(html)).toBe(false);
});
