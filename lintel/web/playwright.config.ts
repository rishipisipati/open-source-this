import { defineConfig } from '@playwright/test';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
// Use the preinstalled Chromium that ships with the `playwright` package (never `playwright install`).
let executablePath: string | undefined;
try {
  executablePath = require('playwright').chromium.executablePath();
} catch {
  executablePath = undefined;
}

const MOCK = 4010;
const WEB = 5174;

export default defineConfig({
  testDir: 'tests/e2e',
  fullyParallel: false,
  workers: 1,
  retries: 0,
  timeout: 30_000,
  reporter: [['list']],
  use: {
    baseURL: `http://localhost:${WEB}`,
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    launchOptions: { executablePath },
    trace: 'off',
  },
  webServer: [
    {
      command: `npx prism mock -p ${MOCK} ../handoff/arch/openapi.yaml`,
      port: MOCK,
      reuseExistingServer: true,
      timeout: 60_000,
    },
    {
      command: `npx vite --port ${WEB} --strictPort`,
      port: WEB,
      reuseExistingServer: true,
      env: { VITE_PROXY_TARGET: `http://localhost:${MOCK}` },
      timeout: 60_000,
    },
  ],
});
