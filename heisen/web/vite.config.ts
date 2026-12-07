import { defineConfig, loadEnv } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

// API_PROXY: where `npm run dev` / `preview` forward /api (Prism mock on 4010 by default,
// the real API on 8080 when the backend slice is up).
export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd(), '');
  const target = env.API_PROXY ?? 'http://127.0.0.1:4010';
  const proxy = { '/api': { target, changeOrigin: true } };
  return {
    plugins: [tailwindcss(), svelte()],
    server: { port: 5173, strictPort: true, proxy },
    preview: { port: 4173, strictPort: true, proxy },
    build: { target: 'es2022', sourcemap: true },
  };
});
