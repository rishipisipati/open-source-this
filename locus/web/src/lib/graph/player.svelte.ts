// Slider playback. Values advance one step per engine response (closed loop), so the animation
// runs exactly as fast as the server can draw it. Values live here while playing; the owner
// commits the final value to the row text on pause.
import type { SliderBounds } from '../api/types';
import { fmtStep } from './num';

interface Live extends SliderBounds {
  name: string;
  value: number;
  dir: 1 | -1;
}

export class Player {
  live = $state<Record<string, Live>>({});
  speeds = $state<Record<string, number>>({});

  get any(): boolean {
    return Object.keys(this.live).length > 0;
  }
  playing(id: string): boolean {
    return id in this.live;
  }
  value(id: string): number | null {
    return this.live[id]?.value ?? null;
  }
  speed(id: string): number {
    return this.speeds[id] ?? 1;
  }
  setSpeed(id: string, s: number) {
    this.speeds[id] = s;
  }
  start(id: string, name: string, value: number, b: SliderBounds) {
    this.live[id] = { name, value, dir: value >= b.max ? -1 : 1, min: b.min, max: b.max, step: b.step };
  }
  /** Stop and return the text to commit (`a = 1.5`), or null if it was not playing. */
  stop(id: string): string | null {
    const l = this.live[id];
    if (!l) return null;
    delete this.live[id];
    return `${l.name} = ${fmtStep(l.value, l.step)}`;
  }
  stopAll(): [string, string][] {
    return Object.keys(this.live).map((id) => [id, this.stop(id) ?? ''] as [string, string]);
  }
  /** Advance every playing slider by one step (ping-pong between min and max). */
  step() {
    for (const [id, l] of Object.entries(this.live)) {
      const delta = l.step * (this.speeds[id] ?? 1);
      let v = l.value + l.dir * Math.max(delta, (l.max - l.min) / 2000);
      if (v >= l.max) {
        v = l.max;
        l.dir = -1;
      } else if (v <= l.min) {
        v = l.min;
        l.dir = 1;
      }
      l.value = Number(v.toFixed(10));
    }
  }
  /** Row text overrides for the evaluate request while playing. */
  overrides(): Map<string, string> {
    const m = new Map<string, string>();
    for (const [id, l] of Object.entries(this.live)) m.set(id, `${l.name} = ${fmtStep(l.value, l.step)}`);
    return m;
  }
}
