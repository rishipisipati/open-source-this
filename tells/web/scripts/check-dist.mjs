// Post-build privacy check (ADR §2, §10). Fails the build if dist/ could fetch, store or load
// anything from elsewhere. Run by `npm run build`.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const dist = fileURLToPath(new URL('../dist', import.meta.url));
const files = [];
(function walk(d) {
  for (const n of readdirSync(d)) {
    const p = join(d, n);
    if (statSync(p).isDirectory()) walk(p);
    else files.push(p);
  }
})(dist);

const problems = [];
const bad = (f, why) => problems.push(`${relative(dist, f)}: ${why}`);

const JS_RULES = [
  [/\bfetch\(/, 'calls fetch('],
  [/\bXMLHttpRequest\b/, 'uses XMLHttpRequest'],
  [/\bnew WebSocket\b/, 'opens a WebSocket'],
  [/\bEventSource\b/, 'uses EventSource'],
  [/\bsendBeacon\b/, 'uses sendBeacon'],
  [/\blocalStorage\b/, 'uses localStorage'],
  [/\bsessionStorage\b/, 'uses sessionStorage'],
  [/\bindexedDB\b/, 'uses indexedDB'],
  [/\bcaches\.(open|keys|match|has|delete)\b/, 'uses Cache Storage'],
  [/\bserviceWorker\b/, 'touches service workers'],
  [/\bgetDirectory\(/, 'uses OPFS'],
  [/document\.cookie/, 'uses cookies'],
  [/setAttribute\(\s*["']style["']/, "sets a style attribute (blocked by style-src 'self')"],
  [/\beval\(/, 'calls eval'],
  [/\bnew Function\(/, 'calls new Function'],
  [/(import\(|from\s*|new URL\(|new Worker\(|importScripts\()\s*["'`]https?:\/\//, 'loads code from an absolute URL'],
];
// Loads in HTML/CSS: src/href/url() pointing off-site.
const LOAD_RULES = [
  [/\s(src|href)\s*=\s*["']?(https?:)?\/\//i, 'loads an absolute URL'],
  [/url\(\s*["']?(https?:)?\/\//i, 'CSS loads an absolute URL'],
  [/@import\s+["']?(url\()?\s*["']?https?:/i, 'CSS imports an absolute URL'],
];

for (const f of files) {
  if (f.endsWith('.wasm')) bad(f, 'a .wasm file would have to be fetched; it must be inlined');
  if (f.endsWith('.map')) bad(f, 'source map in production');
  if (!/\.(js|mjs|css|html)$/.test(f)) continue;
  const text = readFileSync(f, 'utf8');
  if (/\.(js|mjs)$/.test(f)) for (const [re, why] of JS_RULES) if (re.test(text)) bad(f, why);
  if (/\.(css|html)$/.test(f)) for (const [re, why] of LOAD_RULES) if (re.test(text)) bad(f, why);
  if (f.endsWith('.html')) {
    if (/\sstyle\s*=/i.test(text)) bad(f, 'inline style attribute');
    if (/<style[\s>]/i.test(text)) bad(f, 'inline <style> element');
    if (/<script(?![^>]*\ssrc=)[^>]*>/i.test(text)) bad(f, 'inline <script>');
  }
}

const workers = files.filter((f) => /worker.*\.js$/.test(f));
if (workers.length !== 1) problems.push(`expected one worker bundle, found ${workers.length}`);

if (problems.length) {
  console.error('check-dist: FAILED\n  ' + problems.join('\n  '));
  process.exit(1);
}
console.log(`check-dist: ok (${files.length} files, no fetch, no storage, no .wasm, no remote loads)`);
