import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

// Dev: `npm run mock` (Prism on :4010) then `npm run dev`. Override the target with MUSTER_API_TARGET.
const target = process.env.MUSTER_API_TARGET ?? 'http://localhost:4010';

export default defineConfig({
  plugins: [tailwindcss(), svelte()],
  server: {
    port: 5173,
    proxy: { '/api': { target, changeOrigin: false } }
  },
  preview: {
    port: 4173,
    proxy: { '/api': { target, changeOrigin: false } }
  }
});
