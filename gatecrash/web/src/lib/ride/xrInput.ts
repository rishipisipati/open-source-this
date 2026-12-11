// Quest Touch controller input for the VR ride (WebXR "xr-standard" gamepad mapping).
// Edge-detected per frame:  thumbstick flick left/right -> steer,  trigger or grip -> commit / confirm,
// A or X (button 4) -> alt action,  B or Y (button 5) -> menu (pause / back).
export type XrAction = 'left' | 'right' | 'commit' | 'alt' | 'menu';

const FLICK = 0.6;
const REARM = 0.3;

interface PulseActuator {
  pulse?: (intensity: number, ms: number) => Promise<boolean>;
}

export class XrInput {
  private stick = new WeakMap<XRInputSource, boolean>();
  private held = new WeakMap<XRInputSource, boolean[]>();

  poll(session: XRSession): XrAction[] {
    const out: XrAction[] = [];
    for (const src of session.inputSources) {
      const gp = src.gamepad;
      if (!gp) continue;
      // xr-standard: thumbstick on axes 2/3 (touchpad, if any, on 0/1)
      const x = gp.axes.length >= 4 ? (gp.axes[2] ?? 0) : (gp.axes[0] ?? 0);
      const armed = this.stick.get(src) ?? true;
      if (armed && Math.abs(x) > FLICK) {
        out.push(x < 0 ? 'left' : 'right');
        this.stick.set(src, false);
      } else if (!armed && Math.abs(x) < REARM) this.stick.set(src, true);

      const prev = this.held.get(src) ?? [];
      const now = gp.buttons.map((b) => b.pressed);
      const down = (i: number) => !!now[i] && !prev[i];
      if (down(0) || down(1)) out.push('commit');
      if (down(4)) out.push('alt');
      if (down(5)) out.push('menu');
      this.held.set(src, now);
    }
    return out;
  }

  /** Haptic pulse on every controller (intensity 0..1). */
  pulse(session: XRSession | null, intensity: number, ms: number) {
    if (!session) return;
    for (const src of session.inputSources) {
      const act = src.gamepad?.hapticActuators?.[0] as PulseActuator | undefined;
      void act?.pulse?.(intensity, ms).catch(() => false);
    }
  }
}
