import { existsSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

/**
 * Chromium binary to launch. PW_CHROMIUM wins; otherwise a preinstalled browser under PLAYWRIGHT_BROWSERS_PATH
 * or /opt/pw-browsers (CI images ship a revision that may differ from this @playwright/test version).
 * Returns undefined to let Playwright use its own managed browser.
 */
export function chromiumPath(): string | undefined {
  if (process.env.PW_CHROMIUM) return process.env.PW_CHROMIUM;
  for (const root of [process.env.PLAYWRIGHT_BROWSERS_PATH, '/opt/pw-browsers'].filter(Boolean) as string[]) {
    if (!existsSync(root)) continue;
    const dirs = readdirSync(root).filter((d) => /^chromium-\d+$/.test(d)).sort().reverse();
    for (const d of dirs) {
      const bin = join(root, d, 'chrome-linux64', 'chrome');
      if (existsSync(bin)) return bin;
    }
  }
  return undefined;
}
