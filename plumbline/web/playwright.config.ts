import { defineConfig, devices } from '@playwright/test';

// E2E + axe suite against the Prism mock of handoff/arch/openapi.yaml (started below).
const PORT = Number(process.env.E2E_PORT ?? 5173);
export default defineConfig({
  testDir: './tests/e2e',
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 30_000,
  expect: { timeout: 7_000 },
  reporter: [['list']],
  use: {
    baseURL: `http://localhost:${PORT}`,
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    trace: 'retain-on-failure',
    permissions: ['clipboard-read', 'clipboard-write'],
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 } }],
  webServer: [
    {
      command: 'npx -y @stoplight/prism-cli@5.14.2 mock ../handoff/arch/openapi.yaml -p 4010',
      url: 'http://127.0.0.1:4010/api/health',
      reuseExistingServer: true,
      timeout: 120_000,
    },
    {
      command: `npx vite --port ${PORT} --strictPort`,
      url: `http://localhost:${PORT}`,
      reuseExistingServer: true,
      env: { VITE_API_PROXY_TARGET: 'http://127.0.0.1:4010' },
      timeout: 60_000,
    },
  ],
});
