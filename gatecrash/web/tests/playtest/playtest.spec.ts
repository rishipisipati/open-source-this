import { test, expect, type Page } from '@playwright/test';
import { readFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

// Scripted players ride the real game in deterministic mode (?e2e=1) and record pacing/feel metrics.
// Answer key comes from the demo seed so bots can play at a chosen accuracy.

type Seed = { banks: { name: string; items: { stem: string; options: string[]; correct: string }[] }[] };
const seed: Seed = JSON.parse(readFileSync(fileURLToPath(new URL('../../../api/seed/banks.json', import.meta.url)), 'utf8'));
const KEY = new Map<string, string>();
for (const b of seed.banks) for (const it of b.items) KEY.set(it.stem, it.options['ABCD'.indexOf(it.correct)] ?? '');

const EMAIL = process.env.SMOKE_EMAIL ?? 'admin@gatecrash.dev';
const PASSWORD = process.env.SMOKE_PASSWORD ?? 'gatecrash-demo-2026';
const OUT = 'test-results/playtest';
const STEP = 200;

type Pres = { id: number; seq: number; stem: string; options: string[]; speed_limit_kmh: number; gate_distance_m: number; topic: string | null };
type Profile = { name: string; accuracy: number; decideMs: number; commits: boolean; pips: number; maxGates: number };
type Gate = { seq: number; limit: number; dist: number; words: number; gameMsToGate: number; decideMs: number; idleMs: number; commit: string; correct: boolean; health: number; rating: number | null; points: number };

type W = { __gatecrash: { state(): Record<string, unknown>; advance(ms: number): void } };
const st = (p: Page) => p.evaluate(() => (window as unknown as W).__gatecrash.state());
const adv = (p: Page, ms: number) => p.evaluate((m) => { const g = (window as unknown as W).__gatecrash; g.advance(m); return g.state(); }, ms);

let rngState = 42;
const rand = () => ((rngState = (rngState * 1103515245 + 12345) % 2 ** 31) / 2 ** 31);

async function signIn(page: Page) {
  await page.goto('/');
  await page.getByLabel('Email').fill(EMAIL);
  await page.getByLabel('Password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Garage' })).toBeVisible();
}

async function ride(page: Page, bankId: number, prof: Profile, shots: string[] = []) {
  const pres = new Map<number, Pres>();
  const outcomes: Record<string, unknown>[] = [];
  page.on('response', async (r) => {
    if (!/\/api\/rides(\/\d+\/answers)?$/.test(new URL(r.url()).pathname) || r.request().method() !== 'POST') return;
    try {
      const j = await r.json();
      const p = j.presentation ?? j.next;
      if (p) pres.set(p.id, p);
      if (j.outcome) outcomes.push({ ...j.outcome, ride: j.ride });
    } catch { /* ignore */ }
  });
  await page.goto(`/ride/${bankId}?pips=${prof.pips}&e2e=1`);
  await page.waitForFunction(() => (window as unknown as W).__gatecrash?.state().status === 'ready', null, { timeout: 30_000 });

  const gates: Gate[] = [];
  let gameMs = 0;
  let cur: { id: number; t0: number; decided: boolean; tDecide: number } | null = null;
  let shotIdx = 0;
  let seenSkipped = 0;
  const starts = new Map<number, number>();
  const decided = new Map<number, number>();
  const shoot = async (tag: string) => {
    if (!shots.includes(tag) || shotIdx > 8) return;
    shotIdx++;
    await page.screenshot({ path: `${OUT}/${prof.name}-${tag}.png` });
    shots.splice(shots.indexOf(tag), 1);
  };

  let s = await st(page);
  for (let guard = 0; guard < 20000; guard++) {
    if (s.over || gates.length >= prof.maxGates) break;
    if (s.phase === 'approach' && s.presentation_id && (!cur || cur.id !== s.presentation_id)) {
      cur = { id: s.presentation_id as number, t0: gameMs, decided: false, tDecide: 0 };
      starts.set(cur.id, gameMs);
      await shoot('approach-start');
    }
    if (cur && s.phase === 'approach' && !cur.decided && gameMs - cur.t0 >= prof.decideMs) {
      const p = pres.get(cur.id);
      if (p) {
        const right = p.options.indexOf(KEY.get(p.stem) ?? '');
        let lane = rand() < prof.accuracy && right >= 0 ? right : Math.floor(rand() * 4);
        if (lane === right && rand() >= prof.accuracy) lane = (lane + 1) % 4;
        await page.keyboard.press(String(lane + 1));
        cur.decided = true;
        cur.tDecide = gameMs;
        decided.set(cur.id, gameMs);
        if (prof.commits) await page.keyboard.press('Space');
      }
    }
    if (cur && s.phase === 'approach' && typeof s.remaining_m === 'number' && (s.remaining_m as number) < 25) await shoot('gate-close');
    // Record every outcome as it lands (phases can be shorter than one step).
    while (outcomes.length > gates.length + seenSkipped) {
      const o = outcomes[gates.length + seenSkipped] as { presentation_id: number; correct: boolean; commit: string; points: number; ride: { health: number; rating: number | null } };
      const p = pres.get(o.presentation_id);
      if (!p) { seenSkipped++; continue; }
      const words = (p.stem + ' ' + p.options.join(' ')).split(/\s+/).length;
      const t0 = starts.get(p.id) ?? gameMs;
      const td = decided.get(p.id);
      gates.push({ seq: p.seq, limit: p.speed_limit_kmh, dist: p.gate_distance_m, words, gameMsToGate: gameMs - t0, decideMs: td != null ? td - t0 : -1,
        idleMs: td != null ? gameMs - td : 0, commit: o.commit, correct: o.correct, health: o.ride.health, rating: o.ride.rating, points: o.points });
      await shoot(o.correct ? 'crossing-correct' : 'crossing-wrong');
    }
    s = await adv(page, STEP);
    gameMs += STEP;
  }
  const end = await st(page);
  if (end.over) await shoot('game-over');
  console.log(`[${prof.name}] presentations=${pres.size} outcomes=${outcomes.length}`);
  return { gates, totalGameMs: gameMs, ended: !!end.over, health: end.health };
}

function summarize(name: string, r: Awaited<ReturnType<typeof ride>>) {
  const g = r.gates;
  const avg = (xs: number[]) => (xs.length ? Math.round(xs.reduce((a, b) => a + b, 0) / xs.length) : 0);
  const s = {
    profile: name, gates: g.length, ended: r.ended, minutes: +(r.totalGameMs / 60000).toFixed(1),
    accuracy: g.length ? +(g.filter((x) => x.correct).length / g.length).toFixed(2) : 0,
    avgSecToGate: avg(g.map((x) => x.gameMsToGate)) / 1000, maxSecToGate: Math.max(0, ...g.map((x) => x.gameMsToGate)) / 1000,
    avgIdleSecAfterDecision: avg(g.filter((x) => x.decideMs >= 0).map((x) => x.idleMs)) / 1000,
    limits: g.map((x) => x.limit), ratings: g.map((x) => x.rating),
    firstHalfLimit: avg(g.slice(0, g.length >> 1).map((x) => x.limit)), secondHalfLimit: avg(g.slice(g.length >> 1).map((x) => x.limit)),
  };
  mkdirSync(OUT, { recursive: true });
  writeFileSync(`${OUT}/${name}.json`, JSON.stringify({ summary: s, gates: g }, null, 1));
  console.log(JSON.stringify(s));
  return s;
}

const PROFILES: Profile[] = [
  // strong player who reads fast and commits early: does the game reward them or slow them down?
  { name: 'expert', accuracy: 0.92, decideMs: 3000, commits: true, pips: 5, maxGates: 30 },
  // typical learner: ~60% right, commits after reading
  { name: 'learner', accuracy: 0.6, decideMs: 5000, commits: true, pips: 5, maxGates: 30 },
  // hesitant player who never presses forward (timeout every gate)
  { name: 'hesitant', accuracy: 0.6, decideMs: 4000, commits: false, pips: 5, maxGates: 15 },
  // struggling young player: mostly wrong, 3 pips
  { name: 'struggling', accuracy: 0.3, decideMs: 6000, commits: true, pips: 3, maxGates: 30 },
];

test.describe.configure({ mode: 'serial' });
for (const prof of PROFILES) {
  test(`playtest: ${prof.name}`, async ({ page }) => {
    // Swiftshader renders on the CPU: bots ride in a small window unless they take screenshots.
    const shooting = prof.name === 'learner' || prof.name === 'struggling';
    if (!shooting) await page.setViewportSize({ width: 480, height: 300 });
    await signIn(page);
    const shots = prof.name === 'learner' ? ['approach-start', 'gate-close', 'crossing-correct', 'crossing-wrong'] : prof.name === 'struggling' ? ['game-over'] : [];
    const r = await ride(page, 1, prof, shots);
    const s = summarize(prof.name, r);
    expect(s.gates).toBeGreaterThan(0);
    // Sanity invariants a player would notice:
    expect(r.gates.every((x) => x.commit === (prof.commits ? 'boost' : 'timeout'))).toBe(true);
    if (prof.name === 'struggling') expect(r.ended).toBe(true);
  });
}
