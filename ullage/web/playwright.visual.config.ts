import { defineConfig } from '@playwright/test';
import { chromiumPath } from './tests/browser';

// Screenshot review with rich fixture data (route interception). Not part of CI.
export default defineConfig({
  testDir: 'tests/visual',
  workers: 1,
  reporter: [['list']],
  use: { baseURL: 'http://localhost:5173', viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1, launchOptions: { executablePath: chromiumPath() } },
  webServer: { command: 'npx vite --port 5173 --strictPort', url: 'http://localhost:5173', reuseExistingServer: true, timeout: 60_000 },
});
