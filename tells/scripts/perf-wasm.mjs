// Run the browser's wasm package in Node against the perf files (no worker, no DOM).
// usage: node scripts/perf-wasm.mjs <pkg dir> <perf dir>
import { readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const [pkg, dir] = process.argv.slice(2);
const m = await import(pathToFileURL(resolve(pkg, 'tells_wasm.js')).href);
const out = m.initSync({ module: readFileSync(join(pkg, 'tells_wasm_bg.wasm')) });
const files = new Map();
globalThis.__tellsReadRange = (h, off, len, dst) => {
  const b = files.get(h);
  if (!b) return false;
  dst.set(b.subarray(off, off + len));
  return true;
};
const e = new m.Engine(JSON.stringify({ tz: 'UTC', hideNames: false, me: [], dateOrder: [], matches: [] }), []);
const t0 = performance.now();
let h = 0;
for (const name of readdirSync(dir).sort()) {
  const bytes = readFileSync(join(dir, name));
  files.set(++h, bytes);
  e.add_file(h, `f${h}`, name, bytes.length, false, () => {});
}
const t1 = performance.now();
const v = JSON.parse(e.view_json());
const t2 = performance.now();
const msgs = v.exports.reduce((a, x) => a + x.counts.messages, 0);
const me = v.prompts.whoIsYou.map((p) => ({ threadKey: p.threadKey, personKey: p.suggested }));
e.set_choices(JSON.stringify({ tz: 'UTC', hideNames: false, me, dateOrder: [], matches: [] }));
const t3 = performance.now();
e.view_json();
const t4 = performance.now();
const mem = out.memory.buffer.byteLength;
console.log(
  `perf-wasm: messages=${msgs} parse=${((t1 - t0) / 1000).toFixed(2)}s first_view=${((t2 - t1) / 1000).toFixed(2)}s ` +
    `who_is_you_view=${((t4 - t3) / 1000).toFixed(2)}s wasm_memory=${(mem / 1048576).toFixed(0)}MiB`,
);
e.wipe();
e.free();
