/// <reference types="vitest/config" />
import { defineConfig, loadEnv } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

// Dev/preview proxy: `/api` → the API (or the Prism mock of the frozen contract, which serves the
// spec paths without the `/api` server prefix). Override with TRANCHE_API_PROXY.
export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd(), '');
  const target = env.TRANCHE_API_PROXY ?? 'http://localhost:4010';
  const stripPrefix = (env.TRANCHE_API_PROXY_STRIP ?? 'true') === 'true';
  const proxy = {
    '/api': {
      target,
      changeOrigin: true,
      rewrite: stripPrefix ? (p: string) => p.replace(/^\/api/, '') : undefined,
    },
  };
  return {
    plugins: [tailwindcss(), svelte()],
    server: { port: 5173, proxy },
    preview: { port: 4173, proxy },
    build: { target: 'es2022', sourcemap: false },
    test: {
      include: ['src/**/*.test.ts'],
      environment: 'node',
    },
  };
});
