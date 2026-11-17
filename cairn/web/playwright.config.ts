import { defineConfig, devices } from '@playwright/test';

/** E2E + axe suite against the Prism mock of handoff/arch/openapi.yaml (static examples). */
export default defineConfig({
  testDir: './tests/e2e',
  fullyParallel: true,
  workers: 2,
  retries: 0,
  reporter: [['list']],
  timeout: 30_000,
  use: {
    baseURL: 'http://localhost:4173',
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    trace: 'retain-on-failure',
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 } }],
  webServer: [
    {
      command: 'npx -y @stoplight/prism-cli mock ../handoff/arch/openapi.yaml -p 4010',
      url: 'http://127.0.0.1:4010/api/v1/auth/me',
      reuseExistingServer: true,
      timeout: 120_000,
    },
    {
      command: 'npm run build && npx vite preview --port 4173 --strictPort',
      url: 'http://localhost:4173',
      reuseExistingServer: true,
      timeout: 120_000,
      env: { CAIRN_API_PROXY: 'http://127.0.0.1:4010' },
    },
  ],
});
