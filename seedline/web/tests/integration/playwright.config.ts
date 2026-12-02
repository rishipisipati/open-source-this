import { defineConfig } from '@playwright/test';
import { chromiumPath } from '../chromium';

// Smoke test against a REAL running stack (web + API + Postgres with SEED_DEMO=true).
// Usage: SMOKE_BASE_URL=http://127.0.0.1:8080 npm run test:smoke
const baseURL = process.env.SMOKE_BASE_URL;
if (!baseURL) throw new Error('Set SMOKE_BASE_URL to the web origin (for example http://127.0.0.1:8080).');

export default defineConfig({
  testDir: '.',
  testMatch: /smoke\.spec\.ts$/,
  workers: 1,
  retries: 0,
  timeout: 90_000,
  expect: { timeout: 15_000 },
  reporter: [['list']],
  use: {
    baseURL,
    viewport: { width: 1440, height: 900 },
    launchOptions: { executablePath: chromiumPath() },
    trace: 'retain-on-failure',
  },
});
