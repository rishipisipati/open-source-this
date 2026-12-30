import { readFileSync } from 'node:fs';
import type { ServerResponse } from 'node:http';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig, type Plugin } from 'vite';
import { wasmInline } from './vite-plugins/wasm-inline.ts';
import { APP_NAME } from './src/lib/brand.ts';

// One source of truth for response headers (crates/host/security-headers.json).
type HeaderSet = Record<string, string>;
const policy = JSON.parse(
  readFileSync(new URL('../crates/host/security-headers.json', import.meta.url), 'utf8'),
) as { all: HeaderSet; html: HeaderSet; assets: HeaderSet };

function set(res: ServerResponse, h: HeaderSet): void {
  for (const [k, v] of Object.entries(h)) res.setHeader(k, v);
}

/** `vite preview` sends the same headers as tells-host. */
function previewHeaders(): Plugin {
  return {
    name: 'tells-preview-headers',
    configurePreviewServer(server) {
      server.middlewares.use((req, res, next) => {
        set(res, policy.all);
        set(res, req.url?.startsWith('/assets/') ? policy.assets : policy.html);
        next();
      });
    },
  };
}

/** The page title comes from the one brand constant. */
function brandTitle(): Plugin {
  return {
    name: 'tells-brand-title',
    transformIndexHtml: (html) => html.replaceAll('%APP_NAME%', APP_NAME),
  };
}

/**
 * The worker starts only when there is something to read. Preloading its script during page
 * load means starting it later is served from the HTTP cache: nothing goes over the network.
 */
function preloadWorker(): Plugin {
  return {
    name: 'tells-preload-worker',
    apply: 'build',
    transformIndexHtml: {
      order: 'post',
      handler(html, ctx) {
        const worker = Object.keys(ctx.bundle ?? {}).find((f) => /assets\/worker-[^/]+\.js$/.test(f));
        if (!worker) return html;
        return html.replace('</head>', `  <link rel="modulepreload" href="/${worker}" />\n  </head>`);
      },
    },
  };
}

export default defineConfig({
  plugins: [wasmInline(), tailwindcss(), svelte(), previewHeaders(), brandTitle(), preloadWorker()],
  worker: {
    format: 'es',
    plugins: () => [wasmInline()],
  },
  build: {
    target: 'es2022',
    // The modulepreload polyfill contains fetch(); connect-src 'none' would block it anyway.
    modulePreload: { polyfill: false },
    // Nothing inlined as data: URIs (fonts stay files under font-src 'self').
    assetsInlineLimit: 0,
    sourcemap: false,
    reportCompressedSize: false,
  },
  server: { port: 5173 },
  preview: { port: 4173 },
});
