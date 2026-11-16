import { chromium, defineConfig } from '@playwright/test';

/**
 * Integration smoke against a REAL running Muster (API + web), e.g. after `docker compose up`.
 *   SMOKE_BASE_URL=http://localhost:8080 SMOKE_EMAIL=admin@muster.local SMOKE_PASSWORD=muster-demo npm run test:smoke
 */
export default defineConfig({
  testDir: './tests/integration',
  timeout: 60_000,
  expect: { timeout: 15_000 },
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: process.env.SMOKE_BASE_URL ?? 'http://localhost:8080',
    viewport: { width: 1440, height: 900 },
    launchOptions: { executablePath: process.env.PW_CHROMIUM ?? chromium.executablePath() },
    trace: 'retain-on-failure'
  }
});
