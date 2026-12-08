import { defineConfig, devices } from '@playwright/test';

// e2e against the Prism mock of handoff/arch/openapi.yaml, through the Vite dev proxy.
const MOCK_PORT = 4010;
const WEB_PORT = 5173;

export default defineConfig({
  testDir: 'tests/e2e',
  fullyParallel: true,
  workers: 2,
  retries: 0,
  reporter: [['list']],
  timeout: 30_000,
  expect: { timeout: 7_000 },
  use: {
    ...devices['Desktop Chrome'],
    baseURL: `http://127.0.0.1:${WEB_PORT}`,
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    colorScheme: 'dark',
    trace: 'off',
  },
  webServer: [
    {
      command: `npx prism mock ../handoff/arch/openapi.yaml -p ${MOCK_PORT} -h 127.0.0.1`,
      url: `http://127.0.0.1:${MOCK_PORT}/api/health`,
      reuseExistingServer: true,
      timeout: 60_000,
    },
    {
      command: `npx vite --port ${WEB_PORT} --strictPort`,
      url: `http://127.0.0.1:${WEB_PORT}/`,
      env: { API_PROXY: `http://127.0.0.1:${MOCK_PORT}` },
      reuseExistingServer: true,
      timeout: 60_000,
    },
  ],
});
