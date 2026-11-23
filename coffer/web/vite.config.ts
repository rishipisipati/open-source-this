import { defineConfig, type ProxyOptions } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

/**
 * Dev (`vite`): /api -> Prism mock of handoff/arch/openapi.yaml (default http://127.0.0.1:4010).
 * Prism serves the spec paths without the /api server prefix, so the prefix is stripped.
 * Prism does not set cookies; the dev proxy mimics the real server by setting `coffer_session`
 * on a successful login and clearing it on logout (mock only, never in preview/production).
 *
 * Preview (`vite preview`): /api -> real Coffer API at COFFER_API_URL (default http://127.0.0.1:8080),
 * prefix kept. Non-GET requests get `Origin` rewritten to COFFER_PUBLIC_ORIGIN (default: the API URL's
 * origin) so the API's CSRF origin check accepts proxied requests.
 */
const MOCK_URL = process.env.COFFER_MOCK_URL ?? 'http://127.0.0.1:4010';
const API_URL = process.env.COFFER_API_URL ?? 'http://127.0.0.1:8080';
const PUBLIC_ORIGIN = process.env.COFFER_PUBLIC_ORIGIN ?? new URL(API_URL).origin;

const mockProxy: ProxyOptions = {
  target: MOCK_URL,
  changeOrigin: true,
  rewrite: (path) => path.replace(/^\/api/, ''),
  configure(proxy) {
    proxy.on('proxyRes', (proxyRes, req) => {
      const url = req.url ?? '';
      if (req.method === 'POST' && /\/auth\/login$/.test(url) && proxyRes.statusCode === 200) {
        proxyRes.headers['set-cookie'] = ['coffer_session=mock-session; Path=/; HttpOnly; SameSite=Lax'];
      }
      if (req.method === 'POST' && /\/auth\/logout$/.test(url)) {
        proxyRes.headers['set-cookie'] = ['coffer_session=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax'];
      }
    });
  },
};

const apiProxy: ProxyOptions = {
  target: API_URL,
  changeOrigin: true,
  configure(proxy) {
    proxy.on('proxyReq', (proxyReq, req) => {
      if (req.method && req.method !== 'GET' && req.method !== 'HEAD') {
        proxyReq.setHeader('origin', PUBLIC_ORIGIN);
      }
    });
  },
};

export default defineConfig({
  plugins: [tailwindcss(), svelte()],
  server: { port: 5173, strictPort: true, proxy: { '/api': mockProxy } },
  preview: { port: 4173, strictPort: true, proxy: { '/api': apiProxy } },
  build: { target: 'es2022', sourcemap: true },
});
