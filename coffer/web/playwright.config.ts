import { defineConfig, devices } from '@playwright/test';

/** e2e + axe against the Prism mock of handoff/arch/openapi.yaml, served through the Vite dev proxy. */
export default defineConfig({
  testDir: './tests/e2e',
  fullyParallel: true,
  workers: 2,
  retries: 0,
  timeout: 30_000,
  reporter: [['list']],
  use: {
    baseURL: 'http://127.0.0.1:5173',
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    trace: 'retain-on-failure',
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 } }],
  webServer: [
    {
      command: 'npx prism mock ../handoff/arch/openapi.yaml -p 4010 -h 127.0.0.1',
      url: 'http://127.0.0.1:4010/meta',
      reuseExistingServer: true,
      timeout: 60_000,
    },
    {
      command: 'npx vite --host 127.0.0.1 --port 5173',
      url: 'http://127.0.0.1:5173',
      reuseExistingServer: true,
      timeout: 60_000,
    },
  ],
});
