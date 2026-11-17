import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

const target = process.env.CAIRN_API_PROXY ?? 'http://localhost:4010';
const proxy = { '/api': { target, changeOrigin: false } };

export default defineConfig({
  plugins: [tailwindcss(), svelte()],
  server: { proxy },
  preview: { proxy },
  build: { outDir: 'dist', target: 'es2022', sourcemap: false },
});
