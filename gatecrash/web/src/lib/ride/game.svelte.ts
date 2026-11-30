// Ride controller: game time, phases, input, timing and the answer round-trip (Classic + Speedrun).
// Domain rule: correctness, score, health, streak, rating, official time, penalties, splits, medals and fluency
// all come from the API (ride / outcome / events). This file only animates between server values:
// the client gate timer from speed_limit_kmh + gate_distance_m, the blitz boost, and a display run clock that is
// resynced to ride.official_ms after every answer.
import type { AnswerRequest, AnswerResult, GateEvents, Outcome, Presentation, Ride, Split } from '../api/types';
import type { components } from '../api/schema';
import { ApiError, reason } from '../api/client';
import type { Cue } from './sound.svelte';

type GhostGate = components['schemas']['GhostGate'];
export type Phase = 'countdown' | 'straight' | 'approach' | 'crossing' | 'cleared' | 'ending' | 'over';

export interface SceneHooks {
  setGate(options: string[], z: number, curve: number): void;
  showSign(limit: number, z: number, curve: number): void;
  outcome(lane: number, correct: boolean, correctLane: number, reduced: boolean): void;
}

export interface GameDeps {
  answer(rideId: number, req: AnswerRequest): Promise<AnswerResult>;
  quit(rideId: number): Promise<Ride>;
  announce(text: string, assertive?: boolean): void;
  reduced(): boolean;
  onQuestionShown(): void;
  cue(c: Cue): void;
}

const COUNT_STEP = 700;
const GAP = 800; // straight between gates
const BOOST_MS = 1000; // commit reaches the gate in ~1 s from any distance
const SIGN_AHEAD = 110;
const LEAD_MS = 1000; // server opens a gate 1 s after serving it (covers the boost to the previous gate)
const GHOST_SPACING = 55; // metres per gate of ghost lead/lag

const words = (s: string) => s.split(/\s+/).filter(Boolean).length;

export class RideGame {
  ride = $state<Ride>() as Ride;
  pres = $state<Presentation | null>(null);
  lane = $state(1);
  phase = $state<Phase>('countdown');
  countdown = $state<string | null>('3');
  cardVisible = $state(false);
  remaining = $state(0);
  distance = $state(0);
  speedKmh = $state(0);
  committed = $state(false);
  boosting = $state(false);
  why = $state<{ text: string; id: number } | null>(null);
  pop = $state<{ points: number; early: number; id: number } | null>(null);
  lastOutcome = $state<Outcome | null>(null);
  lastEvents = $state<GateEvents | null>(null);
  overTitle = $state<string | null>(null);
  netError = $state<{ message: string; fatal: boolean } | null>(null);
  /** Display run clock (ms): server official_ms + the open gate's local estimate. */
  runMs = $state(0);
  penaltyFlash = $state<number | null>(null);
  heal = $state<number | null>(null);
  splitChip = $state<{ split: Split; id: number } | null>(null);
  lastSplit = $state<Split | null>(null);
  ghostZ = $state<number | null>(null);
  ghostLane = $state(0);
  gateLabels = $state<string[]>([]);
  clearedSeen = $state(false);
  scene: SceneHooks | null = null;

  bikeZ = 0;
  gateZ: number | null = null;
  curve = 0;
  private phaseT = 0;
  private clock = 0;
  private qT = 0;
  private travelled = 0;
  private commitAt = -1;
  private boostFrom = 0;
  private boostD = 0;
  private boostT = BOOST_MS;
  private kickAt = -1;
  private speed = 0;
  private endSpeed = 0;
  private next: Presentation | null | undefined = undefined;
  private result: AnswerResult | null = null;
  private pending: AnswerRequest | null = null;
  private whyUntil = 0;
  private splitUntil = 0;
  private seq = 0;
  /** Game clock when the open presentation was served (response arrival / ride start). */
  private servedAt = 0;
  /** Pause + overlay time inside the open presentation (sent as paused_ms). */
  private pausedMs = 0;
  /** In-game overlay time (countdown beyond the lead, bank-cleared choice); wall pauses don't advance the clock. */
  private overlayMs = 0;
  private penaltyAt = -1;
  private penaltyAmt = 0;
  private ghost: GhostGate[] | null = null;
  /** Outcome text spoken together with the next question (one polite announcement). */
  private said = '';
  sends = 0;

  constructor(
    ride: Ride,
    first: Presentation,
    private deps: GameDeps,
  ) {
    this.ride = ride;
    this.pres = first;
    this.speed = first.speed_limit_kmh / 3.6;
    this.runMs = ride.official_ms;
  }

  get speedrun(): boolean {
    return this.ride.mode === 'speedrun';
  }

  get accepting(): boolean {
    return this.phase === 'approach' || this.phase === 'straight' || (this.phase === 'countdown' && this.countdown === 'Go!');
  }

  /** PB ghost timeline (cumulative official ms per gate) from GET .../ghost. */
  setGhost(gates: GhostGate[] | null) {
    this.ghost = gates && gates.length ? gates : null;
  }
  get hasGhost(): boolean {
    return this.ghost != null;
  }

  /** Wall-clock time the screen was paused / showed an overlay while a gate was open. */
  addPaused(ms: number) {
    if (this.pres && this.phase !== 'over' && this.phase !== 'ending') this.pausedMs += ms;
  }

  // ---------------------------------------------------------------- input
  private dismissWhy() {
    if (this.why) this.why = null;
  }
  setLane(i: number) {
    this.dismissWhy();
    if (!this.accepting || this.committed) return;
    const l = Math.max(0, Math.min(3, i));
    if (l === this.lane) return;
    this.lane = l;
    this.deps.announce(`Lane ${l + 1}.`);
  }
  steer(d: number) {
    this.setLane(this.lane + d);
  }
  commit() {
    this.dismissWhy();
    // Next card already showing during the straight: start the approach now so the press isn't dropped.
    if (this.phase === 'straight' && this.cardVisible && this.next) {
      const n = this.next;
      this.next = undefined;
      this.startApproach(n);
    }
    if (this.phase !== 'approach' || this.committed || !this.pres) return;
    const cruise = this.pres.speed_limit_kmh / 3.6;
    this.committed = true;
    this.boosting = true;
    this.commitAt = this.clock;
    this.boostFrom = this.travelled;
    this.boostD = Math.max(0, this.pres.gate_distance_m - this.travelled);
    this.boostT = Math.max(120, Math.min(BOOST_MS, (this.boostD / cruise) * 1000));
    this.deps.cue('rev');
    this.send('boost');
  }

  async quit(): Promise<void> {
    if (this.phase === 'over' || this.phase === 'ending') return;
    try {
      this.ride = await this.deps.quit(this.ride.id);
    } catch (e) {
      this.netError = { message: reason(e), fatal: false };
      return;
    }
    this.pending = null;
    this.result = null;
    this.end(this.ride.end_reason === 'finished' ? 'Bank cleared' : 'Ride ended');
  }

  /** Bank-cleared choice (Classic): keep riding as endless review. */
  keepRiding() {
    if (this.phase !== 'cleared') return;
    const n = this.next;
    if (n) {
      this.showCard(n);
      this.setPhase('straight');
    } else this.end('Ride over');
  }

  // ---------------------------------------------------------------- answer round-trip
  private send(commit: 'boost' | 'timeout') {
    if (!this.pres) return;
    this.pending = {
      presentation_id: this.pres.id,
      lane: this.lane,
      commit,
      response_ms: Math.max(0, Math.min(600000, Math.round(this.qT))),
      paused_ms: Math.max(0, Math.min(600000, Math.round(this.pausedMs + this.overlayMs))),
    };
    void this.deliver(0);
  }

  private async deliver(attempt: number): Promise<void> {
    const req = this.pending;
    if (!req) return;
    this.sends++;
    try {
      const res = await this.deps.answer(this.ride.id, req);
      if (this.pending !== req) return;
      this.pending = null;
      this.result = res;
      // the next presentation is served now: its server clock starts (+1 s lead)
      this.servedAt = this.clock;
      this.pausedMs = 0;
      this.overlayMs = 0;
      if (this.phase === 'crossing') this.apply();
    } catch (e) {
      if (this.pending !== req) return;
      const fatal = e instanceof ApiError && (e.status === 404 || e.status === 409 || e.status === 422);
      if (!fatal && attempt < 2) {
        setTimeout(() => void this.deliver(attempt + 1), 400 * (attempt + 1));
        return;
      }
      this.netError = { message: reason(e), fatal };
    }
  }

  /** Resend the same answer (replays are idempotent on the server). */
  retry() {
    this.netError = null;
    void this.deliver(0);
  }

  private apply() {
    const res = this.result;
    if (!res) return;
    this.result = null;
    const o = res.outcome;
    const ev = res.events;
    const prevOfficial = this.ride.official_ms;
    this.ride = res.ride;
    this.lastOutcome = o;
    this.lastEvents = ev;
    const reduced = this.deps.reduced();
    this.scene?.outcome(o.lane, o.correct, o.correct_lane, reduced);
    const pres = this.pres;
    const answer = pres?.options[o.correct_lane] ?? '';
    if (o.correct) {
      this.deps.cue('correct');
      this.say(`${o.commit === 'timeout' ? `Time's up. Lane ${o.lane + 1} counted. ` : ''}Correct.${this.speedrun ? '' : ` Streak ${res.ride.streak}.`}`);
      this.kickAt = this.clock;
    } else {
      this.deps.cue('wrong');
      const head = o.commit === 'timeout' ? `Time's up. Lane ${o.lane + 1} counted. The answer was ${answer}.` : `Not quite. The answer was ${answer}.`;
      const text = `${head}${o.explanation ? ' ' + o.explanation : ''}`;
      const extra = Math.max(0, words(text) - 25);
      const ms = Math.min(5000, 2000 + Math.ceil(extra / 25) * 500);
      this.why = { text, id: ++this.seq };
      this.whyUntil = this.clock + ms;
      const tail = this.speedrun ? (o.penalty_ms > 0 ? ' Missed. Plus 5 seconds.' : '') : res.ride.health != null ? ` ${res.ride.health} of ${res.ride.pips} health left.` : '';
      this.say(`${text}${tail}`);
    }
    if (o.penalty_ms > 0) {
      this.deps.cue('penalty');
      this.penaltyFlash = ++this.seq;
      this.penaltyAt = this.clock;
      this.penaltyAmt = o.penalty_ms;
    }
    if (ev.pip_restored) {
      this.heal = ++this.seq;
      this.deps.cue('heal');
      this.say(`Health restored. ${res.ride.health} of ${res.ride.pips}.`);
    }
    if (ev.split) {
      const s = ev.split;
      this.splitChip = { split: s, id: ++this.seq };
      this.lastSplit = s;
      this.splitUntil = this.clock + 4000;
      this.deps.cue(s.pb_delta_ms != null && s.pb_delta_ms < 0 ? 'splitAhead' : 'splitBehind');
      const n = 5;
      this.say(
        s.pb_delta_ms == null
          ? `Split ${s.index} of ${n}. First run: setting your best.`
          : `Split ${s.index} of ${n}: ${(Math.abs(s.pb_delta_ms) / 1000).toFixed(1)} seconds ${s.pb_delta_ms < 0 ? 'ahead of' : 'behind'} your best.`,
      );
    }
    this.runMs = prevOfficial;
    this.pop = { points: o.points, early: o.early_bonus, id: ++this.seq };
    this.committed = false;
    this.boosting = false;
    this.next = res.next;
    if (res.next == null || res.ride.status === 'ended') {
      this.end(res.ride.end_reason === 'finished' ? (this.speedrun ? 'Course cleared' : 'Bank cleared') : res.ride.end_reason === 'quit' ? 'Ride ended' : 'Ride over');
      if (res.ride.end_reason === 'finished') this.deps.cue('fanfare');
    } else if (ev.finish_line && !this.speedrun && !this.clearedSeen) {
      this.clearedSeen = true;
      this.cardVisible = false;
      this.deps.cue('fanfare');
      this.say('Bank cleared! Every question answered right at least once.');
      this.flush();
      this.setPhase('cleared');
    } else {
      // next question shows at once (no fade); the straight gap follows
      this.showCard(res.next);
      this.setPhase('straight');
    }
  }

  private say(t: string) {
    this.said = this.said ? `${this.said} ${t}` : t;
  }
  private flush() {
    if (this.said) this.deps.announce(this.said);
    this.said = '';
  }

  private end(title: string) {
    this.overTitle = title;
    this.endSpeed = this.speed;
    this.cardVisible = false;
    this.boosting = false;
    this.why = null;
    this.setPhase('ending');
    if (!this.speedrun) this.say(`Ride over. ${this.ride.gates} gates.`);
    this.flush();
  }

  private setPhase(p: Phase) {
    this.phase = p;
    this.phaseT = 0;
  }

  private showCard(p: Presentation) {
    this.pres = p;
    this.cardVisible = true;
    this.distance = p.gate_distance_m;
    this.remaining = p.gate_distance_m;
    this.scene?.showSign(p.speed_limit_kmh, this.bikeZ - SIGN_AHEAD, p.curve);
    const opts = p.options.map((o, i) => `Lane ${i + 1}: ${o}.`).join(' ');
    const before = this.said;
    this.said = '';
    this.deps.announce(`${before ? before + ' ' : ''}Question ${p.seq}: ${p.stem} ${opts} Speed limit ${p.speed_limit_kmh}. You are in lane ${this.lane + 1}.`);
    this.deps.onQuestionShown();
  }

  private startApproach(p: Presentation) {
    this.pres = p;
    this.qT = 0;
    this.travelled = 0;
    this.committed = false;
    this.commitAt = -1;
    this.curve = p.curve;
    this.gateZ = this.bikeZ - p.gate_distance_m; // true distance (no visual compression)
    this.gateLabels = [...p.options];
    this.scene?.setGate(p.options, this.gateZ, p.curve);
    this.speed = p.speed_limit_kmh / 3.6;
    this.setPhase('approach');
  }

  // ---------------------------------------------------------------- simulation (game ms)
  step(dt: number) {
    this.clock += dt;
    this.phaseT += dt;
    const reduced = this.deps.reduced();
    const cruise = (this.pres?.speed_limit_kmh ?? 90) / 3.6;
    let mult = 1;
    if (this.kickAt >= 0 && this.clock - this.kickAt < 500 && !reduced) mult = 1.3 - 0.3 * ((this.clock - this.kickAt) / 500);
    let dz = 0;

    switch (this.phase) {
      case 'countdown': {
        const t = this.phaseT;
        const prev = this.countdown;
        this.speed = 0;
        if (t < COUNT_STEP) this.countdown = '3';
        else if (t < 2 * COUNT_STEP) this.countdown = '2';
        else if (t < 3 * COUNT_STEP) this.countdown = '1';
        else {
          this.countdown = 'Go!';
          if (this.pres) {
            // the first gate was served at ride start; the countdown beyond the 1 s lead is overlay time
            this.overlayMs += Math.max(0, this.clock - LEAD_MS);
            this.showCard(this.pres);
            this.startApproach(this.pres);
          }
        }
        if (this.countdown !== prev || (t <= dt && prev === '3')) this.deps.cue(this.countdown === 'Go!' ? 'go' : 'count');
        break;
      }
      case 'straight':
        this.speed = cruise * mult;
        dz = (this.speed * dt) / 1000;
        if (this.phaseT >= GAP && this.next) {
          const n = this.next;
          this.next = undefined;
          this.startApproach(n);
        }
        break;
      case 'approach':
      case 'crossing': {
        this.qT += dt;
        const gd = this.pres?.gate_distance_m ?? 0;
        if (this.committed && this.commitAt >= 0 && this.phase === 'approach') {
          // blitz: ease from cruise into a surge that lands on the gate after boostT
          const u = Math.min(1, (this.clock - this.commitAt) / this.boostT);
          const k = Math.min(1, (cruise * this.boostT) / 1000 / Math.max(0.01, this.boostD));
          const f = (x: number) => k * x + (1 - k) * (x * x * (3 - 2 * x));
          const next = this.boostFrom + this.boostD * f(u);
          dz = Math.max(0, next - this.travelled);
          this.speed = dt > 0 ? (dz * 1000) / dt : cruise;
        } else {
          this.speed = cruise * mult;
          dz = (this.speed * dt) / 1000;
        }
        this.travelled += dz;
        if (this.phase === 'approach' && this.travelled >= gd - 1e-6) {
          this.deps.cue('whoosh');
          if (!this.committed && !this.pending && !this.result) {
            this.deps.cue('revSoft');
            this.send('timeout');
          }
          this.boosting = false;
          this.setPhase('crossing');
          if (this.result) this.apply();
        }
        break;
      }
      case 'cleared':
        // overlay choice: scene slows, the next gate's clock is held (counted as paused)
        this.speed = cruise * Math.max(0.25, 1 - this.phaseT / 1000);
        dz = (this.speed * dt) / 1000;
        this.overlayMs += dt;
        break;
      case 'ending':
        this.speed = this.endSpeed * Math.max(0, 1 - this.phaseT / 600);
        dz = (this.speed * dt) / 1000;
        if (this.phaseT >= 600) this.setPhase('over');
        break;
      case 'over':
        this.speed = 0;
        break;
    }
    if (this.countdown === 'Go!' && this.phase !== 'countdown' && this.clock > 4 * COUNT_STEP) this.countdown = null;
    this.bikeZ -= dz;
    if (this.phase === 'approach' || this.phase === 'crossing') {
      this.remaining = Math.max(0, (this.pres?.gate_distance_m ?? 0) - this.travelled);
    } else if (this.phase !== 'straight') this.gateZ = null;
    this.speedKmh = this.speed * 3.6;
    if (this.why && this.clock > this.whyUntil) this.why = null;
    if (this.splitChip && this.clock > this.splitUntil) this.splitChip = null;
    this.tickClock();
    this.tickGhost();
  }

  /** Display run clock: server official time + the open gate's estimate (counts only inside open gates). */
  private tickClock() {
    let live = 0;
    const open = this.pres && this.cardVisible && (this.phase === 'approach' || this.phase === 'straight' || (this.phase === 'crossing' && this.pending != null));
    if (open && this.pres) live = Math.max(0, Math.min(this.pres.timeout_ms, this.clock - this.servedAt - LEAD_MS - this.overlayMs));
    let base = this.ride.official_ms;
    if (this.penaltyAt >= 0) {
      const t = this.clock - this.penaltyAt;
      if (t < 300 && !this.deps.reduced()) base -= this.penaltyAmt * (1 - t / 300);
      else this.penaltyAt = -1;
    }
    this.runMs = base + live;
  }

  private tickGhost() {
    const g = this.ghost;
    if (!g || !this.speedrun || this.phase === 'countdown') {
      this.ghostZ = null;
      return;
    }
    const t = this.runMs;
    let idx = 0;
    while (idx < g.length && (g[idx] as GhostGate).t_ms <= t) idx++;
    const prevT = idx > 0 ? (g[idx - 1] as GhostGate).t_ms : 0;
    const nextT = idx < g.length ? (g[idx] as GhostGate).t_ms : prevT;
    const frac = idx < g.length && nextT > prevT ? (t - prevT) / (nextT - prevT) : 0;
    const ghostProg = idx + frac;
    const gd = this.pres?.gate_distance_m ?? 1;
    const mine = this.ride.gates + (this.phase === 'approach' ? Math.min(1, this.travelled / gd) : 0);
    const ahead = Math.max(-40, Math.min(420, (ghostProg - mine) * GHOST_SPACING));
    this.ghostZ = this.bikeZ - ahead;
    this.ghostLane = idx < g.length ? (g[idx] as GhostGate).seq % 4 : 1;
  }

  /** Snapshot for tests (`?e2e=1` -> window.__gatecrash.state()). */
  snapshot() {
    return {
      phase: this.phase,
      countdown: this.countdown,
      mode: this.ride.mode,
      seq: this.pres?.seq ?? null,
      presentation_id: this.pres?.id ?? null,
      lane: this.lane,
      remaining_m: Math.round(this.remaining * 10) / 10,
      distance_m: this.distance,
      gate_ahead_m: this.gateZ == null ? null : Math.round((this.bikeZ - this.gateZ) * 10) / 10,
      gate_labels: this.gateLabels,
      committed: this.committed,
      awaiting: this.pending != null,
      sends: this.sends,
      health: this.ride.health,
      pips: this.ride.pips,
      score: this.ride.score,
      streak: this.ride.streak,
      status: this.ride.status,
      end_reason: this.ride.end_reason,
      run_ms: Math.round(this.runMs),
      official_ms: this.ride.official_ms,
      penalty_ms: this.ride.penalty_ms,
      cleared: this.ride.cleared_count,
      target: this.ride.target_count,
      split: this.lastSplit ? { index: this.lastSplit.index, pb_delta_ms: this.lastSplit.pb_delta_ms } : null,
      ghost: this.hasGhost,
      ghost_visible: this.ghostZ != null,
      why: this.why?.text ?? null,
      last: this.lastOutcome ? { correct: this.lastOutcome.correct, commit: this.lastOutcome.commit, lane: this.lastOutcome.lane } : null,
      over: this.phase === 'over',
    };
  }
}
