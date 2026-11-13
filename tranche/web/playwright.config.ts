import { defineConfig, devices } from '@playwright/test';

/**
 * e2e runs against `vite preview` (production build) proxying /api to the Prism mock of the
 * frozen contract (handoff/arch/openapi.yaml). `shots` renders dev screenshots with the rich
 * Northwind fixture layered over Prism (tests/fixtures/mockApi.ts); run it with `npm run shots`.
 */
// PW_BASE_URL=http://localhost:5173 reuses an already-running dev server (and Prism) instead.
const external = process.env.PW_BASE_URL;

export default defineConfig({
  timeout: 30_000,
  expect: { timeout: 7_000 },
  fullyParallel: true,
  workers: process.env.CI ? 2 : 4,
  reporter: [['list']],
  use: {
    baseURL: external ?? 'http://localhost:4173',
    trace: 'retain-on-failure',
    viewport: { width: 1440, height: 900 },
  },
  projects: [
    { name: 'e2e', testDir: './tests/e2e', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } } },
    { name: 'shots', testDir: './tests/shots', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2 } },
  ],
  webServer: external ? [] : [
    {
      command: 'npx prism mock ../handoff/arch/openapi.yaml -p 4010 --errors=false',
      port: 4010,
      reuseExistingServer: !process.env.CI,
      timeout: 60_000,
      stdout: 'ignore',
    },
    {
      command: 'npm run build && npx vite preview --port 4173 --strictPort',
      port: 4173,
      reuseExistingServer: !process.env.CI,
      timeout: 180_000,
    },
  ],
});
