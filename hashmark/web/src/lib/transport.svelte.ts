// Shared playback clock for <video> and the sim canvas: time_ms, playing, rate, seek(ms).
// J/K/L shuttle: negative rates step the clock (video is paused and its currentTime driven).
import { FRAME_MS } from './time';

export const RATES = [0.25, 0.5, 1, 1.5, 2];

export class Transport {
  time = $state(0);
  playing = $state(false);
  rate = $state(1);
  /** Shuttle multiplier from J/L (1, 2, 4; negative = reverse). 0 = not shuttling. */
  shuttle = $state(0);
  duration = $state(0);
  follow = $state(true);
  video: HTMLVideoElement | null = null;
  /** Pause automatically when the clock reaches this time (clip playback). */
  stopAt: number | null = null;
  onstop: (() => void) | null = null;
  private raf = 0;
  private last = 0;

  get effRate(): number {
    return this.shuttle !== 0 ? this.shuttle : this.rate;
  }
  attach() {
    const loop = (now: number) => {
      this.raf = requestAnimationFrame(loop);
      const dt = this.last ? now - this.last : 0;
      this.last = now;
      if (!this.playing) return;
      const r = this.effRate;
      const v = this.video;
      if (v && r > 0) {
        if (v.paused) void v.play().catch(() => (this.playing = false));
        if (v.playbackRate !== r) v.playbackRate = r;
        this.time = Math.round(v.currentTime * 1000);
      } else {
        let t = this.time + dt * r;
        if (t <= 0) {
          t = 0;
          this.pause();
        }
        if (this.duration > 0 && t >= this.duration) {
          t = this.duration;
          this.pause();
        }
        this.time = Math.round(t);
        if (v) v.currentTime = this.time / 1000;
      }
      if (this.stopAt != null && r > 0 && this.time >= this.stopAt) {
        const cb = this.onstop;
        this.stopAt = null;
        this.pause();
        cb?.();
      }
    };
    this.raf = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(this.raf);
  }
  play() {
    if (this.duration > 0 && this.time >= this.duration) this.seek(0);
    this.playing = true;
  }
  pause() {
    this.playing = false;
    this.shuttle = 0;
    this.video?.pause();
  }
  toggle() {
    if (this.playing) this.pause();
    else {
      this.shuttle = 0;
      this.play();
    }
  }
  seek(ms: number) {
    const max = this.duration > 0 ? this.duration : Number.MAX_SAFE_INTEGER;
    this.time = Math.max(0, Math.min(max, Math.round(ms)));
    if (this.video) this.video.currentTime = this.time / 1000;
  }
  step(frames: number) {
    this.pause();
    this.seek(this.time + frames * FRAME_MS);
  }
  /** J (dir -1) / L (dir +1): repeated presses go 1x, 2x, 4x in that direction. */
  shuttleBy(dir: 1 | -1) {
    const cur = this.shuttle;
    const next = Math.sign(cur) === dir ? Math.min(4, Math.abs(cur) * 2) * dir : dir;
    this.shuttle = next;
    this.playing = true;
    if (next < 0) this.video?.pause();
  }
  /** Play [from, to] then stop (clip / instance playback). */
  playRange(from: number, to: number, onstop?: () => void) {
    this.seek(from);
    this.stopAt = to;
    this.onstop = onstop ?? null;
    this.shuttle = 0;
    this.play();
  }
}

/** Transport shortcuts shared by Code / Analyze / Playlists. Returns true when the key was handled. */
export function transportKey(e: KeyboardEvent, t: Transport, extra: { prev?: () => void; next?: () => void; help?: () => void } = {}): boolean {
  if (e.ctrlKey || e.metaKey || e.altKey) return false;
  const k = e.key;
  if (k === ' ' || k === 'k' || k === 'K') {
    if (k === ' ' || !t.shuttle) t.toggle();
    else t.pause();
  } else if (k === 'j' || k === 'J') t.shuttleBy(-1);
  else if (k === 'l' || k === 'L') t.shuttleBy(1);
  else if (k === ',' || k === '<') {
    if (e.shiftKey) t.seek(t.time - 5000);
    else t.step(-1);
  } else if (k === '.' || k === '>') {
    if (e.shiftKey) t.seek(t.time + 5000);
    else t.step(1);
  } else if (k === 'Home') t.seek(0);
  else if (k === 'End') t.seek(t.duration);
  else if (k === '[' && extra.prev) extra.prev();
  else if (k === ']' && extra.next) extra.next();
  else if (k === '?' && extra.help) extra.help();
  else return false;
  e.preventDefault();
  return true;
}
