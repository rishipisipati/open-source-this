import { defineConfig, devices } from '@playwright/test';

// Smoke test against a REAL API. Point FOGLINE_WEB_URL at the web app (nginx, or
// `API_PROXY=http://127.0.0.1:7340 npm run build && npm run preview`, which serves :4173).
const base = process.env.FOGLINE_WEB_URL ?? 'http://127.0.0.1:4173';

export default defineConfig({
  testDir: 'tests/integration',
  workers: 1,
  retries: 0,
  reporter: [['list']],
  timeout: 90_000,
  expect: { timeout: 10_000 },
  use: {
    ...devices['Desktop Chrome'],
    baseURL: base,
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
  },
});
