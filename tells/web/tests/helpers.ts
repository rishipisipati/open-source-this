// Shared helpers for the e2e suites. Marker exports are crafted here (no real data).
import { mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { expect, type Page } from '@playwright/test';

// ---------- markers ----------
// Names: allowed on the main thread while loaded; must be gone after a wipe.
// Message text: must never reach the main thread. Each is sent once, never 5+ times by the owner.
export const OWNER = 'Rowan Testperson';
export const M = {
  nameWa: 'Qzvnamewa Kxmarker',
  nameFb: 'Qzvnamefb Jwmarker',
  textOwnerWa: 'qztextownwa7k',
  textOtherWa: 'qztextothwa3m',
  textOwnerFb: 'qztextownfb5p',
  textOtherFb: 'qztextothfb9r',
};
export const TEXT_MARKERS = [M.textOwnerWa, M.textOtherWa, M.textOwnerFb, M.textOtherFb];
export const NAME_MARKERS = ['Qzvnamewa', 'Kxmarker', 'Qzvnamefb', 'Jwmarker'];
export const ALL_MARKERS = [...TEXT_MARKERS, ...NAME_MARKERS];
/** The owner sends this word 7 times: proves the >= 5 rule is the one path words take. */
export const CONTROL_WORD = 'zebrafivefold';

const WORDS = ['ok', 'see you soon', 'how was it', 'sounds good', 'running late', 'lunch tomorrow?', 'haha yes', 'call later'];

function* conversation(start: number, days: number, seed: number) {
  let r = seed;
  const rnd = () => ((r = (r * 1103515245 + 12345) % 2147483648) / 2147483648);
  for (let d = 0; d < days; d += 2) {
    const base = start + d * 86_400_000 + Math.floor(rnd() * 10) * 3_600_000 + 8 * 3_600_000;
    const n = 2 + Math.floor(rnd() * 4);
    for (let i = 0; i < n; i++) {
      yield { ts: base + i * 240_000, owner: (i + d) % 2 === 0, text: WORDS[Math.floor(rnd() * WORDS.length)]! };
    }
  }
}

function pad(n: number) {
  return String(n).padStart(2, '0');
}

/** Android 24h, day first (days > 12 settle the order). */
export function whatsappText(other: string, ownerMarker: string, otherMarker: string): string {
  const lines: string[] = [];
  const msgs = [...conversation(Date.UTC(2023, 0, 13), 360, 7)];
  msgs[40]!.text = `see ${ownerMarker} later`;
  msgs[40]!.owner = true;
  msgs[41]!.text = `${otherMarker} indeed`;
  msgs[41]!.owner = false;
  for (let k = 0; k < 7; k++) {
    msgs[60 + k * 4]!.text = `${CONTROL_WORD} again`;
    msgs[60 + k * 4]!.owner = true;
  }
  for (const m of msgs) {
    const d = new Date(m.ts);
    const stamp = `${pad(d.getUTCDate())}/${pad(d.getUTCMonth() + 1)}/${d.getUTCFullYear()}, ${pad(d.getUTCHours())}:${pad(d.getUTCMinutes())}`;
    lines.push(`${stamp} - ${m.owner ? OWNER : other}: ${m.text}`);
  }
  return lines.join('\n') + '\n';
}

/** Facebook-style thread JSON (current layout) with a profile file, zipped. */
export function facebookZip(other: string, ownerMarker: string, otherMarker: string): Buffer {
  const msgs = [...conversation(Date.UTC(2022, 5, 14), 500, 11)];
  msgs[30]!.text = `${ownerMarker} ok`;
  msgs[30]!.owner = true;
  msgs[31]!.text = `ok ${otherMarker}`;
  msgs[31]!.owner = false;
  const thread = {
    participants: [{ name: other }, { name: OWNER }],
    messages: msgs
      .reverse()
      .map((m) => ({ sender_name: m.owner ? OWNER : other, timestamp_ms: m.ts, content: m.text, is_geoblocked_for_viewer: false })),
    title: other,
    is_still_participant: true,
    thread_path: 'inbox/friendthread_1234567890',
  };
  const profile = { profile_v2: { name: { full_name: OWNER, first_name: 'Rowan', last_name: 'Testperson' } } };
  return zip([
    ['your_facebook_activity/messages/inbox/friendthread_1234567890/message_1.json', JSON.stringify(thread)],
    ['personal_information/profile_information/profile_information.json', JSON.stringify(profile)],
  ]);
}

// ---------- minimal stored ZIP writer ----------
const CRC = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();
function crc32(b: Buffer): number {
  let c = 0xffffffff;
  for (const x of b) c = CRC[(c ^ x) & 0xff]! ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
export function zip(entries: [string, string][]): Buffer {
  const locals: Buffer[] = [];
  const centrals: Buffer[] = [];
  let offset = 0;
  for (const [name, text] of entries) {
    const data = Buffer.from(text, 'utf8');
    const nameB = Buffer.from(name, 'utf8');
    const crc = crc32(data);
    const lh = Buffer.alloc(30);
    lh.writeUInt32LE(0x04034b50, 0);
    lh.writeUInt16LE(20, 4);
    lh.writeUInt16LE(0x0800, 6);
    lh.writeUInt16LE(0, 8);
    lh.writeUInt32LE(0, 10);
    lh.writeUInt32LE(crc, 14);
    lh.writeUInt32LE(data.length, 18);
    lh.writeUInt32LE(data.length, 22);
    lh.writeUInt16LE(nameB.length, 26);
    lh.writeUInt16LE(0, 28);
    const ch = Buffer.alloc(46);
    ch.writeUInt32LE(0x02014b50, 0);
    ch.writeUInt16LE(20, 4);
    ch.writeUInt16LE(20, 6);
    ch.writeUInt16LE(0x0800, 8);
    ch.writeUInt16LE(0, 10);
    ch.writeUInt32LE(0, 12);
    ch.writeUInt32LE(crc, 16);
    ch.writeUInt32LE(data.length, 20);
    ch.writeUInt32LE(data.length, 24);
    ch.writeUInt16LE(nameB.length, 28);
    ch.writeUInt32LE(offset, 42);
    locals.push(lh, nameB, data);
    centrals.push(ch, nameB);
    offset += lh.length + nameB.length + data.length;
  }
  const cd = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(entries.length, 8);
  end.writeUInt16LE(entries.length, 10);
  end.writeUInt32LE(cd.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, cd, end]);
}

/** Writes export A (WhatsApp) and B (Facebook ZIP) to a fresh temp dir. */
export function markerExports(): { dir: string; a: string; b: string } {
  const dir = mkdtempSync(join(tmpdir(), 'tells-markers-'));
  const a = join(dir, 'WhatsApp Chat with Friend One.txt');
  const b = join(dir, 'facebook-testperson-2024-06-01.zip');
  writeFileSync(a, whatsappText(M.nameWa, M.textOwnerWa, M.textOtherWa));
  writeFileSync(b, facebookZip(M.nameFb, M.textOwnerFb, M.textOtherFb));
  return { dir, a, b };
}

// ---------- page helpers ----------
/** Records every worker->main message as JSON, in the page (installed before app code runs). */
export async function recordWorkerMessages(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const rec: string[] = [];
    Object.defineProperty(window, '__tellsRecorded', { value: rec });
    const W = window.Worker;
    window.Worker = class extends W {
      constructor(url: string | URL, opts?: WorkerOptions) {
        super(url, opts);
        this.addEventListener('message', (e: MessageEvent) => {
          rec.push(JSON.stringify(e.data));
        });
      }
    };
  });
}

export async function recorded(page: Page): Promise<string[]> {
  return page.evaluate(() => (window as unknown as { __tellsRecorded: string[] }).__tellsRecorded.slice());
}

/** Waits until a view newer than `after` messages has arrived and the UI is idle. */
export async function waitForView(page: Page, after: number): Promise<string> {
  await expect
    .poll(async () => (await recorded(page)).slice(after).some((m) => m.startsWith('{"type":"view"')), { timeout: 60_000 })
    .toBe(true);
  await expect(page.getByRole('dialog', { name: /Reading your files|Removing/ })).toHaveCount(0, { timeout: 60_000 });
  const all = await recorded(page);
  const views = all.filter((m) => m.startsWith('{"type":"view"'));
  return JSON.stringify(JSON.parse(views[views.length - 1]!).view);
}

export async function closePrompts(page: Page): Promise<void> {
  for (let i = 0; i < 6; i++) {
    const d = page.getByRole('dialog', { name: /Which one is you|day or the month/ });
    if ((await d.count()) === 0) return;
    await page.keyboard.press('Escape');
  }
}

export async function loadSample(page: Page): Promise<void> {
  await page.goto('/');
  await page.getByRole('button', { name: 'Try it with sample data' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Your tells' })).toBeVisible({ timeout: 60_000 });
}

export async function nav(page: Page, name: string): Promise<void> {
  const sections = page.getByRole('navigation', { name: 'Sections' });
  if (!(await sections.isVisible())) await page.getByRole('button', { name: 'Sections' }).click();
  await sections.getByRole('button', { name, exact: true }).click();
  await expect(page.locator('#screen-title')).toBeFocused();
}

export const SCREEN_NAMES = [
  'Your tells', 'Rhythm', 'People', 'Where you talk', 'According to Meta', 'Watching', 'Your voice', "What's in here", 'Call it',
];
