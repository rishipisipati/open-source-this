// Load the demo sample through the wasm package in Node, exactly as the worker does
// (sample_files -> add_file via __tellsReadRange), and print the view JSON (UTC, no choices).
// usage: node scripts/wasm-demo.mjs <pkg dir> > view.json
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const pkg = process.argv[2];
const m = await import(pathToFileURL(resolve(pkg, 'tells_wasm.js')).href);
m.initSync({ module: readFileSync(join(pkg, 'tells_wasm_bg.wasm')) });
const DEMO = ['fb-current', 'fb-e2ee', 'ig-2026', 'wa-android-12h-mdy', 'wa-iphone', 'wa-group'];
const files = new Map();
globalThis.__tellsReadRange = (h, off, len, dst) => {
  const b = files.get(h);
  if (!b) return false;
  dst.set(b.subarray(off, off + len));
  return true;
};
const e = new m.Engine(JSON.stringify({ tz: 'UTC', hideNames: false, me: [], dateOrder: [], matches: [] }), []);
let h = 0;
for (const v of DEMO) {
  const arr = m.sample_files(v);
  for (let i = 0; i < arr.length; i += 2) {
    const bytes = arr[i + 1];
    files.set(++h, bytes);
    e.add_file(h, i === 0 ? `s-${v}` : `s-${v}-${i / 2}`, arr[i], bytes.length, true, () => {});
  }
}
process.stdout.write(e.view_json());
