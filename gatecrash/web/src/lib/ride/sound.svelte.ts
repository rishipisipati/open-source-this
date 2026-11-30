// Procedural WebAudio cues (spec-v2 sound table). No files. The AudioContext is created on the first
// user gesture (unlock()); every cue is also shown visually. Mute (M) persists in localStorage.
import { load, save } from '../game/lanes';

const MUTE_KEY = 'gatecrash.muted';
export type Cue = 'whoosh' | 'correct' | 'wrong' | 'heal' | 'penalty' | 'splitAhead' | 'splitBehind' | 'count' | 'go' | 'fanfare' | 'rev' | 'revSoft';

class Sound {
  muted = $state(load(MUTE_KEY) === '1');
  private ctx: AudioContext | null = null;
  private master: GainNode | null = null;
  /** The rev that plays while a locked-in answer races to its gate; the outcome resolves or stalls it. */
  private revVoice: { oscs: OscillatorNode[]; gain: GainNode; lp: BiquadFilterNode } | null = null;
  private noiseBuf: AudioBuffer | null = null;

  /** Call from a keydown/pointerdown handler. Safe to call repeatedly. */
  unlock() {
    if (this.ctx) {
      if (this.ctx.state === 'suspended') void this.ctx.resume();
      return;
    }
    try {
      const AC = window.AudioContext ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (!AC) return;
      this.ctx = new AC();
      this.master = this.ctx.createGain();
      this.master.gain.value = this.muted ? 0 : 0.5;
      this.master.connect(this.ctx.destination);
    } catch {
      this.ctx = null;
    }
  }

  get unlocked() {
    return this.ctx != null;
  }

  toggle() {
    this.muted = !this.muted;
    save(MUTE_KEY, this.muted ? '1' : '0');
    if (this.master && this.ctx) this.master.gain.setTargetAtTime(this.muted ? 0 : 0.5, this.ctx.currentTime, 0.03);
  }

  private noise(): AudioBuffer | null {
    if (!this.ctx) return null;
    if (!this.noiseBuf) {
      const n = Math.floor(this.ctx.sampleRate * 0.5);
      this.noiseBuf = this.ctx.createBuffer(1, n, this.ctx.sampleRate);
      const d = this.noiseBuf.getChannelData(0);
      for (let i = 0; i < n; i++) d[i] = Math.random() * 2 - 1;
    }
    return this.noiseBuf;
  }

  private tone(type: OscillatorType, freq: number, at: number, dur: number, vol: number, endFreq?: number, decay = 0.05) {
    const c = this.ctx;
    if (!c || !this.master) return;
    const o = c.createOscillator();
    const g = c.createGain();
    o.type = type;
    o.frequency.setValueAtTime(freq, at);
    if (endFreq) o.frequency.exponentialRampToValueAtTime(endFreq, at + dur);
    g.gain.setValueAtTime(0.0001, at);
    g.gain.exponentialRampToValueAtTime(vol, at + 0.008);
    g.gain.setValueAtTime(vol, at + dur);
    g.gain.exponentialRampToValueAtTime(0.0001, at + dur + decay);
    o.connect(g).connect(this.master);
    o.start(at);
    o.stop(at + dur + decay + 0.02);
  }

  private burst(at: number, dur: number, vol: number, filter: BiquadFilterType, f0: number, f1?: number) {
    const c = this.ctx;
    const buf = this.noise();
    if (!c || !this.master || !buf) return;
    const s = c.createBufferSource();
    s.buffer = buf;
    const f = c.createBiquadFilter();
    f.type = filter;
    f.frequency.setValueAtTime(f0, at);
    if (f1) f.frequency.exponentialRampToValueAtTime(f1, at + dur);
    const g = c.createGain();
    g.gain.setValueAtTime(vol, at);
    g.gain.exponentialRampToValueAtTime(0.0001, at + dur);
    s.connect(f).connect(g).connect(this.master);
    s.start(at);
    s.stop(at + dur + 0.02);
  }

  play(cue: Cue) {
    const c = this.ctx;
    if (!c || this.muted) return;
    const t = c.currentTime + 0.01;
    switch (cue) {
      case 'whoosh':
        this.burst(t, 0.28, 0.18, 'bandpass', 400, 2400);
        break;
      case 'rev':
        this.rev(t, 1.0, 0.16);
        break;
      case 'revSoft':
        this.rev(t, 0.35, 0.08);
        break;
      case 'correct':
        this.resolveRev(t, true);
        this.tone('triangle', 660, t, 0.09, 0.3);
        this.tone('triangle', 990, t + 0.09, 0.09, 0.3, undefined, 0.22);
        break;
      case 'wrong':
        this.resolveRev(t, false);
        this.tone('sine', 140, t, 0.2, 0.35, 60);
        this.burst(t, 0.06, 0.3, 'lowpass', 500);
        // stall sputter: three uneven backfire pops
        [0.09, 0.2, 0.36].forEach((d, i) => this.burst(t + d, 0.05, 0.22 - i * 0.05, 'lowpass', 900 - i * 200));
        break;
      case 'heal':
        [520, 660, 880].forEach((f, i) => this.tone('sine', f, t + i * 0.07, 0.07, 0.25));
        break;
      case 'penalty':
        this.tone('square', 220, t, 0.12, 0.2);
        break;
      case 'splitAhead':
      case 'splitBehind':
        this.tone('sine', 880, t, 0.07, 0.3);
        this.tone('sine', cue === 'splitAhead' ? 1175 : 660, t + 0.13, 0.07, 0.3);
        break;
      case 'count':
        this.tone('sine', 440, t, 0.12, 0.3);
        break;
      case 'go':
        this.tone('sine', 880, t, 0.3, 0.3);
        break;
      case 'fanfare':
        [523.25, 659.25, 783.99, 1046.5].forEach((f, i) => this.tone('triangle', f, t + i * 0.14, i === 3 ? 0.5 : 0.14, 0.35));
        this.burst(t + 0.42, 0.08, 0.15, 'highpass', 5000);
        break;
    }
  }

  /**
   * Rev-up for a locked-in answer: two detuned saws through an opening low-pass, pitch climbing with one
   * quick gear-shift dip halfway (rise, dip, rise). It holds at the top until the outcome resolves it.
   */
  private rev(at: number, dur: number, vol: number) {
    const c = this.ctx;
    if (!c || !this.master) return;
    this.killRev(at);
    const gain = c.createGain();
    const lp = c.createBiquadFilter();
    lp.type = 'lowpass';
    lp.Q.value = 4;
    lp.frequency.setValueAtTime(350, at);
    lp.frequency.exponentialRampToValueAtTime(1800, at + dur);
    gain.gain.setValueAtTime(0.0001, at);
    gain.gain.exponentialRampToValueAtTime(vol, at + 0.06);
    const shift = at + dur * 0.45;
    const oscs = [0, 7].map((detune) => {
      const o = c.createOscillator();
      o.type = 'sawtooth';
      o.detune.value = detune;
      o.frequency.setValueAtTime(70, at);
      o.frequency.exponentialRampToValueAtTime(165, shift);
      o.frequency.exponentialRampToValueAtTime(120, shift + 0.07);
      o.frequency.exponentialRampToValueAtTime(230, at + dur);
      o.connect(lp);
      o.start(at);
      o.stop(at + dur + 1.5); // safety stop if no outcome ever arrives
      return o;
    });
    lp.connect(gain).connect(this.master);
    // fade on its own if nothing resolves it (quit, network error)
    gain.gain.setValueAtTime(vol, at + dur + 0.6);
    gain.gain.exponentialRampToValueAtTime(0.0001, at + dur + 1.4);
    this.revVoice = { oscs, gain, lp };
  }

  /** Correct: a bright upshift blip and a quick fade. Wrong: the engine chokes (pitch plunge, filter shut). */
  private resolveRev(at: number, ok: boolean) {
    const v = this.revVoice;
    if (!v) return;
    this.revVoice = null;
    for (const o of v.oscs) {
      o.frequency.cancelScheduledValues(at);
      o.frequency.setValueAtTime(o.frequency.value, at);
      if (ok) o.frequency.exponentialRampToValueAtTime(300, at + 0.08);
      else o.frequency.exponentialRampToValueAtTime(32, at + 0.28);
    }
    v.lp.frequency.cancelScheduledValues(at);
    v.lp.frequency.setValueAtTime(v.lp.frequency.value, at);
    v.lp.frequency.exponentialRampToValueAtTime(ok ? 2600 : 180, at + (ok ? 0.08 : 0.25));
    v.gain.gain.cancelScheduledValues(at);
    v.gain.gain.setValueAtTime(Math.max(0.0001, v.gain.gain.value), at);
    v.gain.gain.exponentialRampToValueAtTime(0.0001, at + (ok ? 0.35 : 0.3));
    for (const o of v.oscs) {
      try {
        o.stop(at + 0.45);
      } catch {
        /* already scheduled */
      }
    }
  }

  private killRev(at: number) {
    const v = this.revVoice;
    if (!v) return;
    this.revVoice = null;
    v.gain.gain.cancelScheduledValues(at);
    v.gain.gain.setValueAtTime(Math.max(0.0001, v.gain.gain.value), at);
    v.gain.gain.exponentialRampToValueAtTime(0.0001, at + 0.05);
    for (const o of v.oscs) {
      try {
        o.stop(at + 0.08);
      } catch {
        /* already scheduled */
      }
    }
  }

  /** Silence any rev still playing (leaving the ride, pausing). */
  stopEngine() {
    if (this.ctx) this.killRev(this.ctx.currentTime);
  }
}

export const sound = new Sound();
