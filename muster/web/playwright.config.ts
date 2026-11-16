import { chromium, defineConfig, devices } from '@playwright/test';

/**
 * E2E + axe against the Prism mock of handoff/arch/openapi.yaml.
 * Uses the preinstalled Chromium (never `playwright install`).
 */
const PORT = Number(process.env.WEB_PORT ?? 5173);
const executablePath = process.env.PW_CHROMIUM ?? chromium.executablePath();

export default defineConfig({
  testDir: './tests',
  timeout: 30_000,
  expect: { timeout: 7_000 },
  fullyParallel: false,
  workers: 2,
  reporter: [['list']],
  use: {
    baseURL: `http://localhost:${PORT}`,
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    launchOptions: { executablePath },
    trace: 'retain-on-failure'
  },
  projects: [
    { name: 'e2e', testDir: './tests/e2e', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, launchOptions: { executablePath } } },
    { name: 'visual', testDir: './tests/visual', use: { viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1, launchOptions: { executablePath } } }
  ],
  webServer: [
    {
      command: 'npx prism mock ../handoff/arch/openapi.yaml -p 4010 --errors=false',
      port: 4010,
      reuseExistingServer: true,
      timeout: 60_000
    },
    {
      command: `npx vite --port ${PORT} --strictPort`,
      port: PORT,
      reuseExistingServer: true,
      timeout: 60_000
    }
  ]
});
