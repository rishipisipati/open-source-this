import { defineConfig } from '@playwright/test';

// Integration smoke against a REAL Heisen API + this SPA.
//   HEISEN_WEB_URL  where the SPA is served (default: starts vite preview on :4174 proxying HEISEN_API_URL)
//   HEISEN_API_URL  real API origin (default http://127.0.0.1:8080)
//   HEISEN_EMAIL / HEISEN_PASSWORD  demo admin (defaults from backend status / .env.example)
const api = process.env.HEISEN_API_URL ?? 'http://127.0.0.1:8080';
const web = process.env.HEISEN_WEB_URL;

export default defineConfig({
  testDir: 'tests/integration',
  workers: 1,
  retries: 0,
  reporter: [['list']],
  timeout: 90_000,
  use: {
    baseURL: web ?? 'http://localhost:4174',
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
  },
  webServer: web
    ? undefined
    : {
        command: 'npm run build && npx vite preview --port 4174 --strictPort',
        url: 'http://localhost:4174',
        reuseExistingServer: true,
        timeout: 120_000,
        env: { API_PROXY: api },
      },
});
