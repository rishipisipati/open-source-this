// Resolves `virtual:tells-wasm` to the wasm bytes as a base64 string (ADR §2).
// The worker decodes it with atob and calls initSync, so nothing is fetched at runtime
// and the app works under `connect-src 'none'`.
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import type { Plugin } from 'vite';

const ID = 'virtual:tells-wasm';
const RESOLVED = '\0' + ID;
const WASM = fileURLToPath(new URL('../src/wasm/pkg/tells_wasm_bg.wasm', import.meta.url));

export function wasmInline(): Plugin {
  return {
    name: 'tells-wasm-inline',
    resolveId(id) {
      return id === ID ? RESOLVED : null;
    },
    load(id) {
      if (id !== RESOLVED) return null;
      let bytes: Buffer;
      try {
        bytes = readFileSync(WASM);
      } catch {
        throw new Error('web/src/wasm/pkg is missing. Run scripts/build-wasm.sh first.');
      }
      this.addWatchFile(WASM);
      return `export default ${JSON.stringify(bytes.toString('base64'))};`;
    },
  };
}
