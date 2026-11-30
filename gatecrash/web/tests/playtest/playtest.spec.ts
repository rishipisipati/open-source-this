import { test, expect, type Page } from '@playwright/test';
import { readFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

// Scripted players ride the real game in deterministic mode (?e2e=1) and record pacing/feel metrics.
// Each bot has a "true ability" θ and answers per the Rasch model using the seed's item difficulty,
// so the adaptive engine sees realistic behaviour. Requires the demo seed (answer key + difficulties).
//   SMOKE_BASE_URL=http://localhost:4173 npm run test:playtest   → metrics in test-results/playtest/

type SeedItem = { stem: string; options: string[]; correct: string; difficulty?: number };
type Seed = { banks: { name: string; items: SeedItem[] }[] };
const seed: Seed = JSON.parse(readFileSync(fileURLToPath(new URL('../../../api/seed/banks.json', import.meta.url)), 'utf8'));
const KEY = new Map<string, { answer: string; b: number }>();
for (const bk of seed.banks) for (const it of bk.items) KEY.set(it.stem, { answer: it.options['ABCD'.indexOf(it.correct)] ?? '', b: it.difficulty ?? 0 });

const EMAIL = process.env.SMOKE_EMAIL ?? 'admin@gatecrash.dev';
const PASSWORD = process.env.SMOKE_PASSWORD ?? 'gatecrash-demo-2026';
const OUT = 'test-results/playtest';
const STEP = 200;

type Pres = { id: number; seq: number; stem: string; options: string[]; speed_limit_kmh: number; gate_distance_m: number };
type Bot = { name: string; mode: 'classic' | 'speedrun'; bank: number; theta: number; decideMs: number; pips?: number; maxGates: number; shots?: string[] };
type W = { __gatecrash: { state(): Record<string, unknown>; advance(ms: number): void } };
const st = (p: Page) => p.evaluate(() => (window as unknown as W).__gatecrash.state());
const adv = (p: Page, ms: number) => p.evaluate((m) => { const g = (window as unknown as W).__gatecrash; g.advance(m); return g.state(); }, ms);

let rng = 7;
const rand = () => ((rng = (rng * 1103515245 + 12345) % 2 ** 31) / 2 ** 31);

async function signIn(page: Page) {
  await page.goto('/');
  await page.getByLabel('Email').fill(EMAIL);
  await page.getByLabel('Password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Garage' })).toBeVisible();
}

async function play(page: Page, bot: Bot) {
  const pres = new Map<number, Pres>();
  let outcomes = 0;
  let correct = 0;
  page.on('response', async (r) => {
    if (r.request().method() !== 'POST' || !/\/api\/rides(\/\d+\/answers)?$/.test(new URL(r.url()).pathname)) return;
    try {
      const j = await r.json();
      const p = j.presentation ?? j.next;
      if (p) pres.set(p.id, p);
      if (j.outcome) { outcomes++; if (j.outcome.correct) correct++; }
    } catch { /* ignore */ }
  });
  const url = bot.mode === 'classic' ? `/ride/${bot.bank}?pips=${bot.pips ?? 5}&e2e=1` : `/ride/${bot.bank}?mode=speedrun&seed=1&e2e=1`;
  await page.goto(url);
  await page.waitForFunction(() => (window as unknown as W).__gatecrash?.state().status === 'ready', null, { timeout: 30_000 });
  const shots = [...(bot.shots ?? [])];
  const shoot = async (tag: string) => {
    if (!shots.includes(tag)) return;
    shots.splice(shots.indexOf(tag), 1);
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.evaluate(() => (window as unknown as W).__gatecrash.advance(16));
    await page.screenshot({ path: `${OUT}/${bot.name}-${tag}.png` });
    await page.setViewportSize({ width: 480, height: 300 });
  };

  let gameMs = 0;
  let decidedFor: number | null = null;
  const missed = new Set<string>();
  let approachStart = 0;
  let lastId: number | null = null;
  let s = await st(page);
  let sawGhost = false, sawSplit = false, sawWhy = false;
  for (let guard = 0; guard < 30000; guard++) {
    if (s.over || outcomes >= bot.maxGates) break;
    if (s.ghost_visible) sawGhost = true;
    if (s.split) { if (!sawSplit) await shoot('split'); sawSplit = true; }
    if (s.why) { if (!sawWhy) await shoot('why'); sawWhy = true; }
    const id = s.presentation_id as number | null;
    if (s.phase === 'approach' && id && id !== lastId) { lastId = id; approachStart = gameMs; }
    if (s.phase === 'approach' && id && decidedFor !== id && gameMs - approachStart >= bot.decideMs) {
      const p = pres.get(id);
      if (p) {
        const k = KEY.get(p.stem);
        const right = k ? p.options.indexOf(k.answer) : -1;
        // Real players see the correct answer in the "why" banner after a miss; model short-term memory
        // so a rematch of a missed question is answered correctly 70% of the time (or better if easy).
        const base = k ? 1 / (1 + Math.exp(-(bot.theta - k.b))) : 0.5;
        const pc = missed.has(p.stem) ? Math.max(base, 0.7) : base;
        // correct with probability pc; otherwise one of the three wrong lanes uniformly
        const lane = right < 0 ? Math.floor(rand() * 4) : rand() < pc ? right : (right + 1 + Math.floor(rand() * 3)) % 4;
        await page.keyboard.press(String(lane + 1));
        await page.keyboard.press('Space');
        decidedFor = id;
        if (lane !== right) missed.add(p.stem);
        if (outcomes === 4) await shoot('hud');
      }
    }
    s = await adv(page, STEP);
    gameMs += STEP;
  }
  // let the finish screen settle
  for (let i = 0; i < 20 && !s.over; i++) { s = await adv(page, STEP); gameMs += STEP; }
  if (s.over) await shoot('end');
  return { gates: outcomes, correct, gameMs, over: !!s.over, end_reason: s.end_reason, official_ms: s.official_ms, penalty_ms: s.penalty_ms, cleared: s.cleared, target: s.target, health: s.health, sawGhost, sawSplit, sawWhy };
}

const BOTS: Bot[] = [
  // average learner (true θ = 0) in Classic: v1 equivalent died after ~9 gates
  { name: 'learner-classic', mode: 'classic', bank: 1, theta: 0, decideMs: 3000, maxGates: 60, shots: ['hud', 'why', 'end'] },
  { name: 'learner-classic-b2', mode: 'classic', bank: 2, theta: 0, decideMs: 3000, maxGates: 60 },
  { name: 'learner-classic-b3', mode: 'classic', bank: 3, theta: 0, decideMs: 3000, maxGates: 60 },
  // fast decider in Classic: v1 took ~12.6 s per gate
  { name: 'fast-classic', mode: 'classic', bank: 1, theta: 1.5, decideMs: 1200, maxGates: 25 },
  // expert speedrun of the 40-question bank (seeded PB exists, so a ghost and splits should show)
  { name: 'expert-speedrun', mode: 'speedrun', bank: 1, theta: 3, decideMs: 1200, maxGates: 120, shots: ['split', 'end'] },
  // struggling player speedrun: must finish (penalties, no death)
  { name: 'struggling-speedrun', mode: 'speedrun', bank: 3, theta: -1.5, decideMs: 4000, maxGates: 250 },
];

test.describe.configure({ mode: 'serial' });
for (const bot of BOTS) {
  test(`playtest: ${bot.name}`, async ({ page }) => {
    test.setTimeout(1_200_000);
    await signIn(page);
    await page.setViewportSize({ width: 480, height: 300 });
    const r = await play(page, bot);
    const summary = { bot: bot.name, ...r, minutes: +(r.gameMs / 60000).toFixed(2), secPerGate: r.gates ? +(r.gameMs / 1000 / r.gates).toFixed(2) : null };
    mkdirSync(OUT, { recursive: true });
    writeFileSync(`${OUT}/${bot.name}.json`, JSON.stringify(summary, null, 1));
    console.log(JSON.stringify(summary));
    expect(r.gates).toBeGreaterThan(0);
  });
}
