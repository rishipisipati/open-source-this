// Ride controller: game time, phases, input, timing and the answer round-trip.
// Domain rule: correctness, score, health, streak, rating all come from the API (ride/outcome);
// this file only derives the client timer from speed_limit_kmh and gate_distance_m (per the contract).
import type { AnswerRequest, AnswerResult, Outcome, Presentation, Ride } from '../api/types';
import { ApiError, reason } from '../api/client';
import { letter } from '../game/lanes';

export type Phase = 'countdown' | 'straight' | 'approach' | 'crossing' | 'ending' | 'over';

export interface SceneHooks {
  setGate(options: string[], z: number): void;
  showSign(limit: number, z: number): void;
  outcome(lane: number, correct: boolean, correctLane: number, reduced: boolean): void;
}

export interface GameDeps {
  answer(rideId: number, req: AnswerRequest): Promise<AnswerResult>;
  quit(rideId: number): Promise<Ride>;
  announce(text: string, assertive?: boolean): void;
  reduced(): boolean;
  onQuestionShown(): void;
}

const COUNT_STEP = 700;
const CARD_AT = 1200;
const STRAIGHT = 2500;
const BOOST = 1.6;
const SIGN_AHEAD = 110;

/** Where the gate is drawn for a real remaining distance: far gates are pulled closer (compressed)
 *  so the options are legible early; the last 18 m are true to speed. Timing is unaffected. */
export function visualAhead(remaining: number): number {
  return remaining <= 18 ? remaining : 18 + (remaining - 18) * 0.05;
}

function firstLine(s: string | null | undefined): string {
  if (!s) return '';
  const m = s.split(/\n|(?<=\.)\s/)[0] ?? '';
  return m.trim();
}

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
  toast = $state<{ kind: 'ok' | 'bad'; text: string; id: number } | null>(null);
  pop = $state<{ points: number; early: number; id: number } | null>(null);
  lastOutcome = $state<Outcome | null>(null);
  overTitle = $state<string | null>(null);
  netError = $state<{ message: string; fatal: boolean } | null>(null);
  scene: SceneHooks | null = null;

  bikeZ = 0;
  /** Visual gate z while approaching; null once the gate is world-fixed (crossed). */
  gateZ: number | null = null;
  private phaseT = 0;
  private clock = 0;
  private qT = 0;
  private travelled = 0;
  private commitAt = -1;
  private kickAt = -1;
  private speed = 0;
  private endSpeed = 0;
  private next: Presentation | null | undefined = undefined;
  private result: AnswerResult | null = null;
  private pending: AnswerRequest | null = null;
  private toastUntil = 0;
  private seq = 0;
  sends = 0;

  constructor(
    ride: Ride,
    first: Presentation,
    private deps: GameDeps,
  ) {
    this.ride = ride;
    this.pres = first;
    this.speed = first.speed_limit_kmh / 3.6;
    this.speedKmh = 0;
  }

  get accepting(): boolean {
    return this.phase === 'approach' || this.phase === 'straight' || (this.phase === 'countdown' && this.countdown === 'Go!');
  }

  // ---------------------------------------------------------------- input
  setLane(i: number) {
    if (!this.accepting || this.committed) return;
    const l = Math.max(0, Math.min(3, i));
    if (l === this.lane) return;
    this.lane = l;
    this.deps.announce(`Lane ${letter(l)}.`);
  }
  steer(d: number) {
    this.setLane(this.lane + d);
  }
  commit() {
    // Question card already on screen during the straight: start the approach now so the press isn't dropped.
    if (this.phase === 'straight' && this.cardVisible && this.next) {
      const n = this.next;
      this.next = undefined;
      this.startApproach(n);
    }
    if (this.phase !== 'approach' || this.committed || !this.pres) return;
    this.committed = true;
    this.boosting = true;
    this.commitAt = this.clock;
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
    this.end('Ride ended');
  }

  // ---------------------------------------------------------------- answer round-trip
  private send(commit: 'boost' | 'timeout') {
    if (!this.pres) return;
    this.pending = {
      presentation_id: this.pres.id,
      lane: this.lane,
      commit,
      response_ms: Math.max(0, Math.min(600000, Math.round(this.qT))),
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
    this.ride = res.ride;
    this.lastOutcome = o;
    this.scene?.outcome(o.lane, o.correct, o.correct_lane, this.deps.reduced());
    const pres = this.pres;
    const answerText = pres ? `${letter(o.correct_lane)}: ${pres.options[o.correct_lane] ?? ''}` : letter(o.correct_lane);
    const prefix = o.commit === 'timeout' ? `Time's up: lane ${letter(o.lane)} counted. ` : '';
    const expl = firstLine(o.explanation);
    if (o.correct) {
      this.showToast('ok', `${prefix}Correct.${expl ? ' ' + expl : ''}`, 1600);
      this.deps.announce(`${prefix}Correct. Streak ${res.ride.streak}.`);
      this.kickAt = this.clock;
    } else {
      this.showToast('bad', `${prefix}Not quite. The answer was ${answerText}.${expl ? ' ' + expl : ''}`, 2200);
      this.deps.announce(`${prefix}Not quite. Answer was lane ${letter(o.correct_lane)}, ${pres?.options[o.correct_lane] ?? ''}. ${res.ride.health} of ${res.ride.pips} health left.`);
    }
    this.pop = { points: o.points, early: o.early_bonus, id: ++this.seq };
    this.cardVisible = false;
    this.committed = false;
    this.boosting = false;
    this.next = res.next;
    if (res.next == null || res.ride.status === 'ended') {
      this.end(res.ride.end_reason === 'quit' ? 'Ride ended' : 'Ride over');
    } else {
      this.setPhase('straight');
    }
  }

  private end(title: string) {
    this.overTitle = title;
    this.endSpeed = this.speed;
    this.cardVisible = false;
    this.boosting = false;
    this.setPhase('ending');
    this.deps.announce(`Game over. ${title}. Score ${this.ride.score}.`, true);
  }

  private showToast(kind: 'ok' | 'bad', text: string, ms: number) {
    this.toast = { kind, text, id: ++this.seq };
    this.toastUntil = this.clock + ms;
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
    this.scene?.showSign(p.speed_limit_kmh, this.bikeZ - SIGN_AHEAD);
    const opts = p.options.map((o, i) => `Lane ${letter(i)}: ${o}.`).join(' ');
    this.deps.announce(`Question ${p.seq}: ${p.stem} ${opts} Speed limit ${p.speed_limit_kmh}. You are in lane ${letter(this.lane)}.`);
    this.deps.onQuestionShown();
  }

  private startApproach(p: Presentation) {
    this.pres = p;
    this.qT = 0;
    this.travelled = 0;
    this.committed = false;
    this.commitAt = -1;
    this.gateZ = this.bikeZ - visualAhead(p.gate_distance_m);
    this.scene?.setGate(p.options, this.gateZ);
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
    if (this.committed && this.commitAt >= 0) mult = reduced ? BOOST : 1 + (BOOST - 1) * Math.min(1, (this.clock - this.commitAt) / 400);
    else if (this.kickAt >= 0 && this.clock - this.kickAt < 600) mult = reduced ? 1 : BOOST - (BOOST - 1) * ((this.clock - this.kickAt) / 600);

    switch (this.phase) {
      case 'countdown': {
        const t = this.phaseT;
        this.speed = 0;
        if (t < COUNT_STEP) this.countdown = '3';
        else if (t < 2 * COUNT_STEP) this.countdown = '2';
        else if (t < 3 * COUNT_STEP) this.countdown = '1';
        else {
          this.countdown = 'Go!';
          if (this.pres) {
            this.showCard(this.pres);
            this.startApproach(this.pres);
          }
        }
        break;
      }
      case 'straight':
        this.speed = cruise * mult;
        if (this.phaseT >= CARD_AT && this.next && !this.cardVisible) this.showCard(this.next);
        if (this.phaseT >= STRAIGHT && this.next) {
          const n = this.next;
          this.next = undefined;
          this.startApproach(n);
        }
        break;
      case 'approach':
      case 'crossing':
        this.speed = cruise * mult;
        this.qT += dt;
        if (this.phase === 'approach' && this.travelled >= (this.pres?.gate_distance_m ?? 0)) {
          if (!this.committed && !this.pending && !this.result) this.send('timeout');
          this.setPhase('crossing');
          if (this.result) this.apply();
        }
        break;
      case 'ending':
        this.speed = this.endSpeed * Math.max(0, 1 - this.phaseT / 600);
        if (this.phaseT >= 600) this.setPhase('over');
        break;
      case 'over':
        this.speed = 0;
        break;
    }
    if (this.countdown === 'Go!' && this.phase !== 'countdown' && this.clock > 4 * COUNT_STEP) this.countdown = null;
    const dz = (this.speed * dt) / 1000;
    this.bikeZ -= dz;
    if (this.phase === 'approach' || this.phase === 'crossing') {
      this.travelled += dz;
      this.remaining = Math.max(0, (this.pres?.gate_distance_m ?? 0) - this.travelled);
      this.gateZ = this.phase === 'approach' ? this.bikeZ - visualAhead(this.remaining) : null;
    } else this.gateZ = null;
    this.speedKmh = this.speed * 3.6;
    if (this.toast && this.clock > this.toastUntil) this.toast = null;
  }

  /** Snapshot for tests (`?e2e=1` → window.__gatecrash.state()). */
  snapshot() {
    return {
      phase: this.phase,
      countdown: this.countdown,
      seq: this.pres?.seq ?? null,
      presentation_id: this.pres?.id ?? null,
      lane: this.lane,
      remaining_m: Math.round(this.remaining * 10) / 10,
      distance_m: this.distance,
      committed: this.committed,
      awaiting: this.pending != null,
      sends: this.sends,
      health: this.ride.health,
      pips: this.ride.pips,
      score: this.ride.score,
      streak: this.ride.streak,
      status: this.ride.status,
      last: this.lastOutcome ? { correct: this.lastOutcome.correct, commit: this.lastOutcome.commit, lane: this.lastOutcome.lane } : null,
      over: this.phase === 'over',
    };
  }
}
