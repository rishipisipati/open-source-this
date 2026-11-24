<script lang="ts" module>
  export type VesselState = 'idle' | 'connecting' | 'listening' | 'thinking' | 'speaking' | 'interrupted' | 'wiping';

  const WORD: Record<VesselState, string> = {
    idle: 'waiting',
    connecting: 'calling',
    listening: 'listening',
    thinking: 'thinking',
    speaking: 'speaking',
    interrupted: 'interrupted',
    wiping: 'wiping',
  };

  /** The status line copy for each state (spec 3.3 "Text" column). */
  export function vesselText(s: VesselState, name: string): string {
    switch (s) {
      case 'idle':
        return `${name} is waiting.`;
      case 'connecting':
        return `Calling ${name}...`;
      case 'listening':
        return 'Listening.';
      case 'thinking':
        return 'Thinking.';
      case 'speaking':
        return `${name} is speaking. You can interrupt.`;
      case 'interrupted':
        return 'Interrupted. Listening.';
      case 'wiping':
        return 'Wiping this call.';
    }
  }
</script>

<script lang="ts">
  // The Vessel: an ember in three rings with an aperture that opens with speech (spec section 3).
  // The SVG is rendered once; one rAF loop smooths `level` and writes --v-level on the root, and
  // every motion is a CSS transform/opacity reading it. The loop runs only while not idle and visible.
  let {
    state: vstate = 'idle',
    level = 0,
    size = 380,
    label,
  }: {
    state?: VesselState;
    /** 0..1, or a getter sampled once per animation frame (keeps per-frame work out of Svelte). */
    level?: number | (() => number);
    size?: number;
    label: string;
  } = $props();

  const uid = $props.id();
  let root: SVGSVGElement | null = $state(null);
  let visible = $state(typeof document === 'undefined' ? true : document.visibilityState === 'visible');
  let reduced = $state(false);

  $effect(() => {
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    reduced = mq.matches;
    const on = () => (reduced = mq.matches);
    mq.addEventListener('change', on);
    return () => mq.removeEventListener('change', on);
  });

  $effect(() => {
    const el = root;
    if (!el) return;
    const s = vstate;
    if (s === 'idle' || !visible) {
      el.style.setProperty('--v-level', '0');
      return;
    }
    const src = level;
    const attack = reduced ? 120 : 40;
    const release = reduced ? 120 : 160;
    let v = 0;
    let written = -1;
    let last = performance.now();
    let raf = 0;
    const frame = (now: number) => {
      const dt = Math.min(100, now - last);
      last = now;
      const raw = typeof src === 'function' ? src() : src;
      const target = Math.max(0, Math.min(1, Number.isFinite(raw) ? raw : 0));
      const tau = target > v ? attack : release;
      v += (target - v) * (1 - Math.exp(-dt / tau));
      if (Math.abs(v - written) > 0.002) {
        written = v;
        el.style.setProperty('--v-level', v.toFixed(3));
      }
      raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  });
</script>

<svelte:document onvisibilitychange={() => (visible = document.visibilityState === 'visible')} />

<svg
  bind:this={root}
  class="vessel"
  data-state={vstate}
  viewBox="0 0 400 400"
  width={size}
  height={size}
  role="img"
  aria-label="{label}, {WORD[vstate]}"
  style="--v-level: 0"
>
  <defs>
    <filter id="vb-{uid}" x="-30%" y="-60%" width="160%" height="220%"><feGaussianBlur stdDeviation="6" /></filter>
    <radialGradient id="vh-{uid}">
      <stop offset="0" stop-color="var(--u-aura-mid)" stop-opacity=".42" />
      <stop offset=".55" stop-color="var(--u-aura-mid)" stop-opacity=".12" />
      <stop offset="1" stop-color="var(--u-aura-mid)" stop-opacity="0" />
    </radialGradient>
    <radialGradient id="vl-{uid}">
      <stop offset=".45" stop-color="var(--u-aura-listen)" stop-opacity=".0" />
      <stop offset=".7" stop-color="var(--u-aura-listen)" stop-opacity=".22" />
      <stop offset="1" stop-color="var(--u-aura-listen)" stop-opacity="0" />
    </radialGradient>
    <radialGradient id="vg-{uid}" cx=".4" cy=".34" r=".8">
      <stop offset="0" stop-color="var(--u-aura-core)" />
      <stop offset=".38" stop-color="var(--u-aura-mid)" />
      <stop offset="1" stop-color="var(--u-aura-edge)" />
    </radialGradient>
  </defs>

  <circle class="v-halo" cx="200" cy="200" r="198" fill="url(#vh-{uid})" />
  <circle class="v-halo-listen" cx="200" cy="200" r="198" fill="url(#vl-{uid})" />
  <g class="v-ring v-ring-a"><circle cx="200" cy="200" r="186" fill="none" stroke-width="1" stroke-dasharray="2 9" /></g>
  <g class="v-ring v-ring-b">
    <circle cx="200" cy="200" r="164" fill="none" stroke-width="1.25" stroke-dasharray="90 14 40 14" />
  </g>
  <g class="v-ring v-ring-c"><circle cx="200" cy="200" r="140" fill="none" stroke-width="2" /></g>
  <g class="v-orbit" aria-hidden="true"><circle cx="200" cy="60" r="3" fill="var(--u-aura-core)" /></g>

  <g class="v-body">
    <circle cx="200" cy="200" r="112" fill="url(#vg-{uid})" />
    <path d="M118 168a92 92 0 0 1 120-52" fill="none" stroke="var(--u-aura-core)" stroke-width="2" stroke-linecap="round" opacity=".55" />
    <g class="v-mouth">
      <ellipse class="v-lip-glow" cx="200" cy="214" rx="58" ry="28" fill="var(--u-aura-core)" filter="url(#vb-{uid})" />
      <ellipse cx="200" cy="214" rx="52" ry="22" fill="var(--u-aura-void)" />
      <ellipse cx="200" cy="214" rx="52" ry="22" fill="none" stroke="var(--u-aura-core)" stroke-width="1.5" opacity=".7" />
      <circle class="v-ember" cx="200" cy="214" r="3" fill="var(--u-aura-mid)" />
    </g>
    <circle class="v-shade" cx="200" cy="200" r="113" fill="var(--u-aura-void)" />
    <circle class="v-ash" cx="200" cy="200" r="113" fill="var(--u-aura-wipe)" />
  </g>
  <g class="v-specks" aria-hidden="true">
    <circle cx="288" cy="120" r="2.5" fill="var(--u-aura-core)" opacity=".8" />
    <circle cx="116" cy="96" r="2" fill="var(--u-aura-core)" opacity=".6" />
    <circle cx="318" cy="238" r="1.8" fill="var(--u-aura-core)" opacity=".5" />
  </g>
</svg>

<style>
  .vessel {
    overflow: visible;
    flex: none;
    max-width: 100%;
    height: auto;
    --L: var(--v-level, 0);
  }
  .vessel * {
    transform-box: view-box;
    transform-origin: 200px 200px;
  }
  .v-ring-b circle {
    transform: rotate(-20deg);
  }
  .v-ring circle {
    stroke: var(--u-aura-ring);
    transition: stroke var(--dur-base) linear;
  }
  .v-ring {
    opacity: 0;
    transition: opacity var(--dur-base) var(--ease-out-quick), transform 80ms linear;
  }
  .v-halo,
  .v-halo-listen {
    opacity: 0;
    transition: opacity var(--dur-base) linear;
  }
  .v-mouth {
    transform-origin: 200px 214px;
    transform: scale(var(--mx, 1), var(--my, 0.09));
    transition: transform 160ms var(--ease-out-quick);
  }
  .v-lip-glow {
    opacity: 0;
  }
  .v-shade,
  .v-ash {
    opacity: 0;
    transition: opacity var(--dur-base) linear;
    pointer-events: none;
  }
  .v-orbit,
  .v-specks {
    opacity: 0;
    transition: opacity var(--dur-base) linear;
  }
  .v-body {
    transition: transform var(--dur-slow) var(--ease-out-quick);
  }

  /* idle: dim body, one faint ring, a thin slit, the slow breath */
  [data-state='idle'] .v-shade {
    opacity: 0.45;
  }
  [data-state='idle'] .v-ring-c {
    opacity: 0.35;
  }
  [data-state='idle'] .v-halo {
    opacity: 0.25;
  }
  [data-state='idle'] .v-body,
  [data-state='listening'] .v-body {
    animation: v-breath 4s var(--ease-breath) infinite alternate;
  }

  /* connecting: rings drawn in C, B, A; ring B turns; one spark circles ring C */
  [data-state='connecting'] .v-shade {
    opacity: 0.3;
  }
  [data-state='connecting'] .v-ring-c {
    animation: v-in 400ms ease-out both;
  }
  [data-state='connecting'] .v-ring-b {
    animation:
      v-in 400ms ease-out 300ms both,
      v-turn 40s linear infinite;
  }
  [data-state='connecting'] .v-ring-a {
    animation: v-in 400ms ease-out 600ms both;
  }
  [data-state='connecting'] .v-orbit {
    opacity: 1;
    animation: v-turn 3s linear infinite;
  }
  [data-state='connecting'] .v-orbit circle {
    transform: translateY(80px);
  }
  [data-state='connecting'] .v-halo {
    opacity: 0.35;
  }

  /* listening: cool tint in ring C and halo, follows the mic */
  [data-state='listening'] .v-ring-c {
    opacity: 0.8;
    transform: scale(calc(1 + 0.05 * var(--L)));
  }
  [data-state='listening'] .v-ring-a {
    opacity: 0.45;
  }
  [data-state='listening'] .v-ring-c circle,
  [data-state='listening'] .v-ring-a circle {
    stroke: var(--u-aura-listen);
  }
  [data-state='listening'] .v-halo {
    opacity: 0.35;
  }
  [data-state='listening'] .v-halo-listen {
    opacity: calc(0.3 + 0.5 * var(--L));
  }
  [data-state='listening'] .v-mouth {
    --my: 0.18;
  }

  /* thinking: amber ring B with travelling dashes, closed aperture, a slow pulse */
  [data-state='thinking'] .v-ring-b {
    opacity: 0.9;
  }
  [data-state='thinking'] .v-ring-b circle {
    stroke: var(--u-aura-think);
    animation: v-dash 1.6s linear infinite;
  }
  [data-state='thinking'] .v-ring-c {
    opacity: 0.3;
  }
  [data-state='thinking'] .v-halo {
    opacity: 0.45;
  }
  [data-state='thinking'] .v-mouth {
    --my: 0.045;
  }
  [data-state='thinking'] .v-shade {
    animation: v-pulse 1.2s ease-in-out infinite alternate;
  }

  /* speaking: full ember, all three rings, the aperture follows the output */
  [data-state='speaking'] .v-ring {
    opacity: 0.7;
  }
  [data-state='speaking'] .v-ring-a,
  [data-state='speaking'] .v-ring-c {
    transform: scale(calc(1 + 0.04 * var(--L)));
  }
  [data-state='speaking'] .v-body {
    transform: scale(calc(1 + 0.015 * var(--L)));
    transition: transform 60ms linear;
  }
  [data-state='speaking'] .v-halo {
    opacity: calc(0.6 + 0.4 * var(--L));
  }
  [data-state='speaking'] .v-mouth {
    --mx: calc((50 + 8 * var(--L)) / 52);
    --my: calc((4 + 26 * var(--L)) / 22);
    transition: transform 40ms linear;
  }
  [data-state='speaking'] .v-lip-glow {
    opacity: 0.35;
  }
  [data-state='speaking'] .v-specks {
    opacity: 1;
  }

  /* interrupted: aperture snaps shut, halo flash, one inward ripple */
  [data-state='interrupted'] .v-mouth {
    --my: 0.045;
    transition: none;
  }
  [data-state='interrupted'] .v-halo {
    animation: v-flash 120ms linear;
    opacity: 0.35;
  }
  [data-state='interrupted'] .v-ring-c {
    opacity: 0.8;
    animation: v-ripple 160ms ease-out;
  }
  [data-state='interrupted'] .v-ring-c circle {
    stroke: var(--u-aura-listen);
  }

  /* wiping: rings vanish A, B, C; the body contracts to a point and goes to ash */
  [data-state='wiping'] .v-ring {
    opacity: 0;
    transition: opacity 260ms linear;
  }
  [data-state='wiping'] .v-ring-a {
    transition-delay: 0ms;
  }
  [data-state='wiping'] .v-ring-b {
    transition-delay: 260ms;
  }
  [data-state='wiping'] .v-ring-c {
    transition-delay: 520ms;
  }
  [data-state='wiping'] .v-body {
    transform: scale(0.02);
    transition: transform 800ms var(--ease-breath);
  }
  [data-state='wiping'] .v-ash {
    opacity: 0.85;
    transition: opacity 600ms linear;
  }
  [data-state='wiping'] .v-mouth {
    --my: 0;
  }

  @keyframes v-breath {
    from {
      transform: scale(1);
    }
    to {
      transform: scale(1.015);
    }
  }
  @keyframes v-in {
    from {
      opacity: 0;
    }
    to {
      opacity: 0.7;
    }
  }
  @keyframes v-turn {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes v-dash {
    to {
      stroke-dashoffset: -158;
    }
  }
  @keyframes v-pulse {
    from {
      opacity: 0;
    }
    to {
      opacity: 0.15;
    }
  }
  @keyframes v-flash {
    from {
      opacity: 1;
    }
  }
  @keyframes v-ripple {
    from {
      transform: scale(1.06);
    }
    to {
      transform: scale(0.97);
    }
  }

  /* Reduced motion: no breath, rotation, ripple, ring/body scaling or particles. Level still sets the
     aperture height and halo opacity (information, smoothed at 120 ms by the loop). */
  @media (prefers-reduced-motion: reduce) {
    .vessel .v-body,
    .vessel .v-ring,
    .vessel .v-orbit,
    .vessel .v-ring-b circle,
    .vessel .v-halo {
      animation-name: none !important;
    }
    .vessel .v-ring,
    .vessel .v-body {
      transform: none !important;
    }
    .vessel .v-orbit,
    .vessel .v-specks {
      display: none;
    }
    /* Connecting: the rings appear one at a time in three static steps (300 ms apart). */
    [data-state='connecting'] .v-ring-c,
    [data-state='connecting'] .v-ring-b,
    [data-state='connecting'] .v-ring-a {
      animation-name: v-in !important;
      animation-timing-function: steps(1, start) !important;
    }
    [data-state='wiping'] .v-body {
      transform: scale(0.02) !important;
    }
  }
</style>
