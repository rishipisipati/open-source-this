import { defineConfig } from '@playwright/test';
import base from './playwright.config.ts';

export default defineConfig({
  ...base,
  testIgnore: [],
  testMatch: ['**/perf.spec.ts'],
  timeout: 600_000,
});
