import { load, save } from '../game/lanes';

// Reduced motion: OS preference (Auto) or the in-app toggle (pause menu). Effective value drives
// shake, FOV kick, wobble, speed lines, pulses and count-ups.
export type MotionMode = 'auto' | 'on' | 'off';
const KEY = 'gatecrash.reducedMotion';

class Motion {
  mode = $state<MotionMode>(((): MotionMode => {
    const v = load(KEY);
    return v === 'on' || v === 'off' ? v : 'auto';
  })());
  os = $state(typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches);
  reduced = $derived(this.mode === 'on' || (this.mode === 'auto' && this.os));

  constructor() {
    if (typeof matchMedia === 'function') {
      matchMedia('(prefers-reduced-motion: reduce)').addEventListener('change', (e) => (this.os = e.matches));
    }
  }
  set(m: MotionMode) {
    this.mode = m;
    save(KEY, m);
  }
}
export const motion = new Motion();
