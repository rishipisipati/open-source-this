import { defineConfig, devices } from '@playwright/test';

// Smoke test against a REAL running Plumbline (API + this web app). Nothing is started here.
//   PLUMBLINE_BASE_URL (default http://localhost:4173), PLUMBLINE_ADMIN_PASSWORD, PLUMBLINE_ACCESS_CODE (default PLX-DEMO-0001)
export default defineConfig({
  testDir: './tests/integration',
  workers: 1,
  retries: 0,
  timeout: 90_000,
  expect: { timeout: 15_000 },
  reporter: [['list']],
  use: {
    baseURL: process.env.PLUMBLINE_BASE_URL ?? 'http://localhost:4173',
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    trace: 'retain-on-failure',
    permissions: ['clipboard-read', 'clipboard-write'],
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 } }],
});
