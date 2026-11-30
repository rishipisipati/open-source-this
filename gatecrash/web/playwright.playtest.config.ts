import { defineConfig } from '@playwright/test';
import { chromiumPath } from './tests/browser';

// Bot playtests against a REAL running stack with the demo seed (not part of the default e2e run).
//   SMOKE_BASE_URL=http://localhost:4173 npm run test:playtest
// Each test plays full rides with a scripted player profile and writes metrics to test-results/playtest/.
export default defineConfig({
  testDir: 'tests/playtest',
  workers: 1,
  timeout: 1_200_000,
  reporter: [['line']],
  use: {
    baseURL: process.env.SMOKE_BASE_URL ?? 'http://localhost:8080',
    viewport: { width: 1280, height: 800 },
    deviceScaleFactor: 1,
    launchOptions: { executablePath: chromiumPath(), args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'] },
  },
});
