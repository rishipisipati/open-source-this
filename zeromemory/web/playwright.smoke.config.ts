import { defineConfig } from '@playwright/test';
import { chromiumPath } from './tests/browser';

// Integration smoke against a REAL running stack (not part of the default mock e2e run).
//   SMOKE_BASE_URL=http://localhost:8080 SMOKE_EMAIL=... SMOKE_PASSWORD=... npm run test:smoke
// SMOKE_BASE_URL must serve the SPA and /api same-origin, and be in the API's APP_ORIGIN.
export default defineConfig({
  testDir: 'tests/integration',
  workers: 1,
  timeout: 90_000,
  reporter: [['line']],
  use: {
    baseURL: process.env.SMOKE_BASE_URL ?? 'http://localhost:8080',
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    trace: 'retain-on-failure',
    launchOptions: {
      executablePath: chromiumPath(),
      args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', '--autoplay-policy=no-user-gesture-required'],
    },
  },
});
