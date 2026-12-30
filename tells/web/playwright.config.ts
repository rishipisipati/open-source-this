import { defineConfig, devices } from '@playwright/test';

// E2E runs against the production build served by the real host (crates/host), so the
// tests see the exact response headers users get. Build first: `npm run build`.
export const PORT = 4180;
export default defineConfig({
  testDir: './tests',
  testIgnore: ['**/perf.spec.ts'],
  timeout: 60_000,
  fullyParallel: false,
  workers: 1,
  reporter: [['list']],
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    ...devices['Desktop Chrome'],
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: Number(process.env.TELLS_SCALE ?? 1),
    trace: 'off',
  },
  webServer: {
    command: `cargo run --release -q -p tells-host -- --dir web/dist --addr 127.0.0.1:${PORT}`,
    cwd: '..',
    url: `http://127.0.0.1:${PORT}/`,
    reuseExistingServer: true,
    timeout: 300_000,
    env: { CARGO_TARGET_DIR: process.env.CARGO_TARGET_DIR ?? '../target' },
  },
});
