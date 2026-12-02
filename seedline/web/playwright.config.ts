import { defineConfig } from '@playwright/test';
import { chromiumPath } from './tests/chromium';

// e2e + axe against the Prism mock of handoff/arch/openapi.yaml. Starts Prism (:4010) and Vite (:5179).
const PORT = Number(process.env.E2E_PORT ?? 5179);
export default defineConfig({
  testDir: './tests/e2e',
  fullyParallel: false,
  workers: 2,
  retries: 0,
  timeout: 30_000,
  expect: { timeout: 7_000 },
  reporter: [['list']],
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    launchOptions: { executablePath: chromiumPath() },
    trace: 'retain-on-failure',
  },
  webServer: [
    {
      command: 'npx -y @stoplight/prism-cli@5.14.2 mock ../handoff/arch/openapi.yaml -p 4010 -h 127.0.0.1',
      url: 'http://127.0.0.1:4010/api/v1/products',
      reuseExistingServer: true,
      timeout: 120_000,
      stdout: 'ignore',
    },
    {
      command: `npx vite --host 127.0.0.1 --port ${PORT} --strictPort --bypass-lock`,
      url: `http://127.0.0.1:${PORT}`,
      reuseExistingServer: false,
      timeout: 60_000,
      env: { VITE_PROXY_TARGET: 'http://127.0.0.1:4010', VITE_PROXY_MOCK_SESSION: '0' },
    },
  ],
});
