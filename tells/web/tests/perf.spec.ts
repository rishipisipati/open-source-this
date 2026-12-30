// Performance (npm run test:perf, not in the default suite): 1,000,000 messages
// (a Facebook export with 500k + a WhatsApp chat with 500k lines from tells-samplegen),
// loaded through the real file input. Prints time to first view and main-thread health.
import { execFileSync } from 'node:child_process';
import { existsSync, statSync } from 'node:fs';
import { cpus, totalmem } from 'node:os';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';
import { closePrompts } from './helpers';

const N = Number(process.env.TELLS_PERF_N ?? 500_000);
const root = fileURLToPath(new URL('../../', import.meta.url));
const dir = `${root}target/perf`;
const files = [`${dir}/facebook-perf-${N}.zip`, `${dir}/WhatsApp Chat with Perf Friend.zip`];

test('1M messages: time to first view and responsiveness', async ({ page }) => {
  if (!files.every(existsSync)) {
    execFileSync('cargo', ['run', '--release', '-q', '-p', 'tells-samplegen', '--', '--messages', String(N)], {
      cwd: root,
      stdio: 'inherit',
    });
  }
  const mb = files.reduce((s, f) => s + statSync(f).size, 0) / 1e6;
  await page.goto('/');
  // Heartbeat: longest gap between animation frames, plus long tasks, on the main thread.
  await page.evaluate(() => {
    const w = window as unknown as { __perf: { maxGap: number; frames: number; longTasks: number[]; run: boolean } };
    w.__perf = { maxGap: 0, frames: 0, longTasks: [], run: true };
    let last = performance.now();
    const tick = (t: number) => {
      w.__perf.maxGap = Math.max(w.__perf.maxGap, t - last);
      w.__perf.frames++;
      last = t;
      if (w.__perf.run) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    new PerformanceObserver((l) => l.getEntries().forEach((e) => w.__perf.longTasks.push(Math.round(e.duration)))).observe({
      type: 'longtask',
      buffered: false,
    });
  });
  const t0 = Date.now();
  await page.getByTestId('file-input').setInputFiles(files);
  await expect(page.getByRole('heading', { level: 1, name: 'Your tells' })).toBeVisible({ timeout: 600_000 });
  const firstView = (Date.now() - t0) / 1000;
  const perf = await page.evaluate(() => {
    const w = window as unknown as { __perf: { maxGap: number; frames: number; longTasks: number[]; run: boolean } };
    w.__perf.run = false;
    return { ...w.__perf, longTasks: [...w.__perf.longTasks].sort((a, b) => b - a).slice(0, 5) };
  });
  await closePrompts(page);
  const t1 = Date.now();
  await page.getByRole('switch', { name: 'Hide names' }).click();
  await expect(page.getByRole('switch', { name: 'Hide names' })).toHaveAttribute('aria-checked', 'true');
  await expect.poll(() => page.locator('p[role="status"]', { hasText: 'Working it out' }).count(), { timeout: 120_000 }).toBe(0);
  const hide = (Date.now() - t1) / 1000;

  const machine = `${cpus().length} x ${cpus()[0]?.model ?? 'cpu'}, ${(totalmem() / 2 ** 30).toFixed(1)} GiB RAM`;
  console.log(
    [
      `perf: ${(2 * N).toLocaleString('en-GB')} messages, ${mb.toFixed(1)} MB of ZIPs, Chromium headless, ${machine}`,
      `  time to first view: ${firstView.toFixed(1)} s`,
      `  main thread during import: longest frame gap ${Math.round(perf.maxGap)} ms over ${perf.frames} frames; longest tasks ${perf.longTasks.join(', ') || 'none'} ms`,
      `  Hide names recompute (toggle to idle): ${hide.toFixed(1)} s`,
    ].join('\n'),
  );
  expect(firstView).toBeLessThan(120);
});
