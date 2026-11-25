// Contrast check for web/src/tokens.css (light :root and [data-theme=dark]). Usage: node handoff/design/contrast.mjs
import { readFileSync } from 'node:fs';
const css = readFileSync(new URL('../../web/src/tokens.css', import.meta.url), 'utf8');
const block = (re) => Object.fromEntries([...css.match(re)[1].matchAll(/--u-([\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
const themes = { light: block(/:root \{([^}]*)\}/), dark: block(/:root\[data-theme="dark"\] \{([^}]*)\}/) };
const rgb = (v) => { if (v.startsWith('#')) return [1, 3, 5].map((i) => parseInt(v.slice(i, i + 2), 16));
  const m = v.match(/rgb\((\d+) (\d+) (\d+) \/ ([\d.]+)\)/); return [+m[1], +m[2], +m[3], +m[4]]; };
const over = (fg, bg) => fg.length === 4 ? bg.map((b, i) => fg[i] * fg[3] + b * (1 - fg[3])) : fg;
const lum = (c) => { const [r, g, b] = c.map((x) => { x /= 255; return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4; }); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
const ratio = (a, b) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };
const texts = ['ink', 'ink-2', 'ink-3', 'accent', 'accent-ink'];
const surfaces = ['bg', 'surface', 'surface-2', 'surface-3', 'accent-soft'];
const pairs = [];
for (const t of texts) for (const s of surfaces) pairs.push([t, s]);
pairs.push(['ok', 'ok-soft'], ['ok', 'surface'], ['warn', 'warn-soft'], ['warn', 'surface'], ['chart-4', 'info-soft'],
  ['chart-4', 'surface'], ['ink-2', 'surface-3'], ['danger', 'danger-soft'], ['danger', 'surface'], ['ink-inverse', 'accent'],
  ['ink-inverse', 'accent-hover'], ['ink', 'ghost/surface'], ['ink', 'ok-soft'], ['ink', 'warn-soft'], ['ink', 'info-soft']);
let fail = 0; const rows = [];
for (const [name, T] of Object.entries(themes)) for (const [f, b] of pairs) {
  const bg = b === 'ghost/surface' ? over(rgb(T.ghost), rgb(T.surface)) : rgb(T[b]);
  const r = ratio(rgb(T[f]), bg); if (r < 4.5) fail++;
  rows.push(`| ${name} | ${f} | ${b} | ${r.toFixed(2)} | ${r >= 4.5 ? 'pass' : 'FAIL'} |`);
}
console.log('| theme | text | background | ratio | ≥4.5 |\n|---|---|---|---|---|\n' + rows.join('\n'));
console.log(`\n${rows.length - fail} of ${rows.length} pairs pass 4.5:1.`);
process.exitCode = fail ? 1 : 0;
