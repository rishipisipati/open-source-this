import { defineConfig, loadEnv } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd(), '');
  const target = env.VITE_PROXY_TARGET || process.env.VITE_PROXY_TARGET || 'http://localhost:8080';
  // Keep Origin consistent with the API's public URL so its CSRF check passes through the proxy.
  const proxy = {
    '/api': { target, changeOrigin: false },
    '/oidc': { target, changeOrigin: false },
  };
  return {
    plugins: [tailwindcss(), svelte()],
    server: { proxy },
    preview: { proxy },
    build: { target: 'es2022', sourcemap: false },
  };
});
