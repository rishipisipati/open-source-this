import { defineConfig, loadEnv } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig(({ mode }) => {
  const env = { ...loadEnv(mode, process.cwd(), ''), ...process.env };
  const target = env.API_PROXY || 'http://127.0.0.1:7340';
  const proxy = {
    '/api': {
      target,
      changeOrigin: false,
      // SSE: keep the connection open, no buffering.
      ws: false,
    },
  };
  return {
    plugins: [tailwindcss(), svelte()],
    server: { host: '127.0.0.1', port: 5173, strictPort: true, proxy },
    preview: { host: '127.0.0.1', port: 4173, strictPort: true, proxy },
    build: { outDir: 'dist', target: 'es2022', sourcemap: false },
  };
});
