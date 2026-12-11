import { defineConfig, loadEnv } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import basicSsl from '@vitejs/plugin-basic-ssl';

// API_PROXY_TARGET: where /api is proxied in dev and preview (default: Prism mock on 4010).
// API_PROXY_ORIGIN: optional Origin header to send upstream (the API checks Origin on non-GET).
// VR_HTTPS=1: serve over HTTPS with a self-signed cert on the LAN, so a Quest headset can use WebXR
//             (WebXR needs a secure context). See docs/VR.md.
export default defineConfig(({ mode }) => {
  const env = { ...loadEnv(mode, process.cwd(), ''), ...process.env };
  const target = env.API_PROXY_TARGET || 'http://localhost:4010';
  const origin = env.API_PROXY_ORIGIN;
  const proxy = {
    '/api': {
      target,
      changeOrigin: true,
      configure: (p: { on: (ev: 'proxyReq', cb: (req: { setHeader: (k: string, v: string) => void }) => void) => void }) => {
        if (origin) p.on('proxyReq', (req) => req.setHeader('origin', origin));
      },
    },
  };
  const vrHttps = env.VR_HTTPS === '1';
  return {
    plugins: [tailwindcss(), svelte(), ...(vrHttps ? [basicSsl({ name: 'gatecrash-vr' })] : [])],
    server: { port: 5173, strictPort: true, proxy, ...(vrHttps ? { host: true } : {}) },
    preview: { port: 4173, strictPort: true, proxy, ...(vrHttps ? { host: true } : {}) },
    build: { target: 'es2022', sourcemap: false, chunkSizeWarningLimit: 700 }, // three.js lives in the lazy Ride chunk
  };
});
