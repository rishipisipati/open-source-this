import { defineConfig, devices } from '@playwright/test';

/**
 * Smoke test against a REAL API. Not part of the mock suite.
 * Serve the web app with `CAIRN_API_PROXY=http://<api> npx vite preview` and run:
 *   SMOKE_BASE_URL=http://localhost:4173 npm run test:smoke
 */
const baseURL = process.env.SMOKE_BASE_URL;
if (!baseURL) throw new Error('Set SMOKE_BASE_URL to the web app URL (vite preview proxying /api to a real API).');

export default defineConfig({
  testDir: './tests/integration',
  workers: 1,
  retries: 0,
  reporter: [['list']],
  timeout: 120_000,
  use: { baseURL, viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1, trace: 'retain-on-failure' },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1 } }],
});
