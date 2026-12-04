import { defineConfig, loadEnv, type ProxyOptions } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

// The API checks Origin on unsafe methods. We keep the browser's Origin (changeOrigin: false), so
// requests stay same-origin from the API's point of view. Set VITE_PROXY_ORIGIN to force a value.
export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd(), '');
  const target = env.VITE_API_PROXY_TARGET || 'http://localhost:4010';
  const forcedOrigin = env.VITE_PROXY_ORIGIN;
  const api: ProxyOptions = {
    target,
    changeOrigin: false,
    configure: (proxy) => {
      if (forcedOrigin) proxy.on('proxyReq', (req) => req.setHeader('origin', forcedOrigin));
    },
  };
  return {
    plugins: [tailwindcss(), svelte()],
    server: { port: 5173, strictPort: true, proxy: { '/api': api } },
    preview: { port: 4173, strictPort: true, proxy: { '/api': api } },
    build: { target: 'es2022', sourcemap: true },
  };
});
