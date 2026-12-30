// Wiping (spec "Tests that must pass"): remove = never loaded, full wipe leaves no marker,
// deleted-from-disk removal, and message text never crossing to the main thread.
import { copyFileSync, mkdtempSync, unlinkSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { expect, test, type BrowserContext, type Page } from '@playwright/test';
import {
  ALL_MARKERS, CONTROL_WORD, NAME_MARKERS, TEXT_MARKERS, closePrompts, markerExports, nav, recordWorkerMessages, recorded,
  waitForView,
} from './helpers';

async function heapText(page: Page, context: BrowserContext): Promise<string> {
  const cdp = await context.newCDPSession(page);
  await cdp.send('HeapProfiler.enable');
  await cdp.send('HeapProfiler.collectGarbage');
  await cdp.send('HeapProfiler.collectGarbage');
  const chunks: string[] = [];
  cdp.on('HeapProfiler.addHeapSnapshotChunk', (e) => chunks.push(e.chunk));
  await cdp.send('HeapProfiler.takeHeapSnapshot', { reportProgress: false });
  await cdp.detach();
  return chunks.join('');
}

const fileInput = (page: Page) => page.getByTestId('file-input');

async function loadFiles(page: Page, paths: string[]): Promise<string> {
  const before = (await recorded(page)).length;
  await fileInput(page).setInputFiles(paths);
  const v = await waitForView(page, before);
  await closePrompts(page);
  return v;
}

async function wipe(page: Page): Promise<void> {
  await page.getByRole('button', { name: 'Wipe everything' }).first().click();
  await page.waitForURL((u) => u.pathname === '/' && u.search === '');
  await expect(page.getByRole('heading', { level: 1, name: /See your own habits/ })).toBeVisible();
  await expect(page.getByText('Everything was wiped. Your original files are untouched.')).toBeVisible();
}

test.beforeEach(async ({ page }) => {
  await recordWorkerMessages(page);
});

test('A+B then remove B gives the same view as only A', async ({ page }) => {
  const { a, b } = markerExports();
  await page.goto('/');
  const onlyA = await loadFiles(page, [a]);
  expect(JSON.parse(onlyA).state).toBe('ready');
  await wipe(page);

  const both = await loadFiles(page, [a, b]);
  expect(both).not.toEqual(onlyA);
  expect(JSON.parse(both).exports).toHaveLength(2);
  await nav(page, "What's in here");
  const before = (await recorded(page)).length;
  const fb = JSON.parse(both).exports.find((e: { source: string }) => e.source === 'facebook');
  await page.getByRole('button', { name: `Remove ${fb.label}` }).click();
  const afterRemove = await waitForView(page, before);
  await expect(page.getByText(`${fb.label} was removed.`)).toBeVisible();
  expect(afterRemove).toEqual(onlyA);
});

test('after Wipe everything no marker is left anywhere and no worker runs', async ({ page, context }) => {
  const { a, b } = markerExports();
  await page.goto('/');
  await loadFiles(page, [a, b]);
  // Names are on screen while loaded (allowed); visit screens so they render everywhere.
  for (const s of ['Where you talk', "What's in here", 'Your voice', 'People']) await nav(page, s);
  expect(await page.content()).toContain(NAME_MARKERS[2]);
  // Control: the snapshot method does see a name while it is loaded.
  expect((await heapText(page, context)).includes(NAME_MARKERS[2]!)).toBe(true);

  await wipe(page);

  // DOM, URL, history state
  const html = await page.content();
  for (const m of ALL_MARKERS) expect(html, `DOM holds ${m}`).not.toContain(m);
  for (const m of ALL_MARKERS) expect(page.url()).not.toContain(m);
  const state = await page.evaluate(() => JSON.stringify(history.state));
  for (const m of ALL_MARKERS) expect(state).not.toContain(m);

  // Storage of every kind (all must be empty: the app never writes any).
  const storage = await page.evaluate(async () => ({
    local: localStorage.length,
    session: sessionStorage.length,
    idb: (await indexedDB.databases()).length,
    caches: (await caches.keys()).length,
    cookie: document.cookie,
    sw: (await navigator.serviceWorker.getRegistrations()).length,
  }));
  expect(storage).toEqual({ local: 0, session: 0, idb: 0, caches: 0, cookie: '', sw: 0 });
  expect(await context.cookies()).toEqual([]);

  // No worker survives: Playwright's view and CDP's.
  // (The start page starts no worker until there is something to read.)
  await expect.poll(() => page.workers().length).toBe(0);
  const cdp = await context.newCDPSession(page);
  const { targetInfos } = await cdp.send('Target.getTargets');
  expect(targetInfos.filter((t) => t.type === 'worker' || t.type === 'shared_worker' || t.type === 'service_worker')).toEqual([]);

  // Heap snapshot of the page after garbage collection.
  const snap = await heapText(page, context);
  expect(snap.length).toBeGreaterThan(1000);
  for (const m of ALL_MARKERS) expect(snap.includes(m), `heap holds ${m}`).toBe(false);

  // The new page's recorder saw nothing: no worker has spoken since the wipe.
  expect(await recorded(page)).toEqual([]);
});

test('a file deleted from disk is removed here too (Chromium)', async ({ page }) => {
  const { a, b } = markerExports();
  const dir = mkdtempSync(join(tmpdir(), 'tells-del-'));
  const bCopy = join(dir, 'facebook-testperson-2024-06-01.zip');
  copyFileSync(b, bCopy);
  await page.goto('/');
  const onlyA = await loadFiles(page, [a]);
  await wipe(page);
  const both = await loadFiles(page, [a, bCopy]);
  const fb = JSON.parse(both).exports.find((e: { source: string }) => e.source === 'facebook');

  unlinkSync(bCopy);
  const before = (await recorded(page)).length;
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  const after = await waitForView(page, before);
  await expect(page.getByText(`${fb.label} is no longer on disk, so it was removed here too.`)).toBeVisible();
  expect(after).toEqual(onlyA);
});

test('message text markers never reach the main thread', async ({ page }) => {
  const { a, b } = markerExports();
  await page.goto('/');
  await loadFiles(page, [a, b]);
  // Answer "Which one is you?" so the owner's WhatsApp words are counted too.
  await nav(page, "What's in here");
  const who = page.getByRole('button', { name: 'Which one is you?' });
  if (await who.count()) {
    await who.click();
    const before = (await recorded(page)).length;
    await page.getByRole('radio', { name: /Rowan Testperson/ }).check();
    await page.getByRole('button', { name: "That's me" }).click();
    await waitForView(page, before);
  }
  for (const s of ['Your tells', 'Rhythm', 'People', 'Where you talk', 'Your voice', 'Call it']) await nav(page, s);
  await page.getByRole('switch', { name: 'Hide names' }).click();
  await nav(page, 'People');
  await page.getByRole('switch', { name: 'Hide names' }).click();

  const msgs = await recorded(page);
  expect(msgs.length).toBeGreaterThan(3);
  for (const m of msgs) for (const t of TEXT_MARKERS) expect(m.includes(t), `worker message carried ${t}`).toBe(false);
  // The control word the owner sent 7 times does cross (the one allowed path), proving the check can see words.
  expect(msgs.some((m) => m.includes(CONTROL_WORD))).toBe(true);
  // With Hide names on, no real name crossed in that view.
  const hidden = msgs.filter((m) => m.includes('"hideNames":true'));
  expect(hidden.length).toBeGreaterThan(0);
  for (const m of hidden) for (const n of NAME_MARKERS) expect(m).not.toContain(n);
});
