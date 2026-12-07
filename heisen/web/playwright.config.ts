import { defineConfig, devices } from '@playwright/test';

// e2e: built SPA (vite preview :4173) proxied to the Prism mock (:4010) of handoff/arch/openapi.yaml.
export default defineConfig({
  testDir: 'tests/e2e',
  fullyParallel: true,
  workers: 4,
  retries: 0,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : [['list']],
  timeout: 30_000,
  use: {
    baseURL: 'http://localhost:4173',
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    trace: 'retain-on-failure',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } } },
  ],
  webServer: [
    {
      command: 'npx prism mock -p 4010 -d=false ../handoff/arch/openapi.yaml',
      url: 'http://127.0.0.1:4010/api/v1/health',
      reuseExistingServer: true,
      timeout: 60_000,
    },
    {
      command: 'npm run build && npx vite preview --port 4173 --strictPort',
      url: 'http://localhost:4173',
      reuseExistingServer: true,
      timeout: 120_000,
      env: { API_PROXY: 'http://127.0.0.1:4010' },
    },
  ],
});
