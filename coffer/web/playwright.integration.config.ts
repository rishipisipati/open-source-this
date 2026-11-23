import { defineConfig, devices } from '@playwright/test';

/**
 * Integration smoke against a REAL Coffer API (seeded with COFFER_SEED=fernhill).
 * Serve the built app with `vite preview` (proxies /api to COFFER_API_URL, default http://127.0.0.1:8080)
 * and point COFFER_E2E_BASE_URL at it (default http://127.0.0.1:4173). Not part of the default e2e run.
 */
export default defineConfig({
  testDir: './tests/integration',
  workers: 1,
  retries: 0,
  timeout: 60_000,
  reporter: [['list']],
  use: {
    baseURL: process.env.COFFER_E2E_BASE_URL ?? 'http://127.0.0.1:4173',
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    trace: 'retain-on-failure',
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 } }],
});
