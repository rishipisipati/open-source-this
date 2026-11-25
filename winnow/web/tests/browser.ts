// Use the preinstalled Chromium; never download browsers.
import { createRequire } from 'node:module';

export function chromiumPath(): string | undefined {
  if (process.env.PW_CHROMIUM_PATH) return process.env.PW_CHROMIUM_PATH;
  try {
    const req = createRequire(import.meta.url);
    return (req('playwright') as { chromium: { executablePath(): string } }).chromium.executablePath();
  } catch {
    return undefined;
  }
}
