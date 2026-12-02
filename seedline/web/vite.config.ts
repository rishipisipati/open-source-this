import { defineConfig, loadEnv, type ProxyOptions } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

// The OpenAPI paths already carry the /api/v1 prefix, so the proxy forwards paths unchanged.
// VITE_PROXY_TARGET: where /api goes in `vite` and `vite preview` (Prism mock :4010 or the real API :8080).
// VITE_PROXY_MOCK_SESSION=1: dev-only convenience for Prism, which checks that a seedline_session cookie exists.
export default defineConfig(({ mode }) => {
  const env = { ...loadEnv(mode, process.cwd(), ''), ...process.env };
  const target = env.VITE_PROXY_TARGET || 'http://127.0.0.1:4010';
  const mockSession = env.VITE_PROXY_MOCK_SESSION === '1';
  const proxy: Record<string, ProxyOptions> = {
    '/api': {
      target,
      changeOrigin: false,
      configure(p) {
        p.on('proxyReq', (req) => {
          if (mockSession && !String(req.getHeader('cookie') ?? '').includes('seedline_session=')) {
            req.setHeader('cookie', 'seedline_session=mock');
          }
        });
      },
    },
  };
  return {
    plugins: [tailwindcss(), svelte()],
    server: { port: 5173, strictPort: true, proxy },
    preview: { port: 4173, strictPort: true, proxy },
    build: { target: 'es2022', sourcemap: false },
  };
});
