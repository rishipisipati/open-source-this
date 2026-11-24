import { defineConfig, devices } from '@playwright/test';
import { chromiumPath } from './tests/browser';

// Default e2e + axe suite against the Prism mock of handoff/arch/openapi.yaml (auto-started).
// Chromium: the preinstalled one (tests/browser.ts); never run `playwright install`.
const PORT = 5173;
// Fake mic (a beep) granted without a prompt, and audio that may start without a gesture.
const MEDIA_ARGS = ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', '--autoplay-policy=no-user-gesture-required'];
export default defineConfig({
  testDir: 'tests/e2e',
  fullyParallel: false,
  workers: 1,
  retries: process.env.CI ? 1 : 0,
  timeout: 30_000,
  reporter: [['line']],
  use: {
    baseURL: `http://localhost:${PORT}`,
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    trace: 'retain-on-failure',
    launchOptions: { executablePath: chromiumPath(), args: MEDIA_ARGS },
  },
  projects: [{ name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1, launchOptions: { executablePath: chromiumPath(), args: MEDIA_ARGS } } }],
  webServer: [
    {
      command: 'npx prism mock ../handoff/arch/openapi.yaml -p 4010 -h 127.0.0.1',
      url: 'http://127.0.0.1:4010/api/auth/me',
      // /me returns 401 without a cookie; any HTTP status counts as up
      reuseExistingServer: true,
      timeout: 60_000,
    },
    {
      command: `npx vite --port ${PORT} --strictPort`,
      url: `http://localhost:${PORT}`,
      env: { API_PROXY_TARGET: 'http://127.0.0.1:4010' },
      reuseExistingServer: true,
      timeout: 60_000,
    },
  ],
});
