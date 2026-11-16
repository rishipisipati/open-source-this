import { defineConfig } from '@playwright/test';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
let executablePath: string | undefined;
try {
  executablePath = require('playwright').chromium.executablePath();
} catch {
  executablePath = undefined;
}

/** Integration smoke against a REAL api: SMOKE_BASE_URL = vite preview URL that proxies /api. Run by the lead. */
export default defineConfig({
  testDir: 'tests/integration',
  workers: 1,
  timeout: 60_000,
  reporter: [['list']],
  use: {
    baseURL: process.env.SMOKE_BASE_URL ?? 'http://localhost:4173',
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 1,
    launchOptions: { executablePath },
  },
});
