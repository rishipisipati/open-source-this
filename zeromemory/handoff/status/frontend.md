# FRONTEND lane status: DONE (2026-11-24)
DONE
- Fonts (@fontsource-variable/fraunces full.css, instrument-sans, jetbrains-mono) imported in main.ts.
- gen:api passes --empty-objects-unknown (allOf `type: object` branches otherwise became `& Record<string, never>`,
  making PersonaCreate unusable); api/types.ts re-requires persona fields. schema.d.ts regenerated (no contract change).
- Shell: VesselMark/Logo, TopBar (surface-3 pill, g-key hint on hover/focus, mode chip from /api/health, theme
  toggle hidden < 640 px), `?` shortcuts modal, lib/keys.ts (g-chord + shortcutOk), SignIn copy per spec 5.1.
  Drawer: overlay drawers trap focus (aria-modal true). EmptyState/ErrorState gained title/retryLabel; Select
  gained helper/error; new Range, TextArea, Vessel, VesselMark, Shortcuts components; format.ts bytes/clock/etc.
- Call module src/lib/call/: protocol.ts, audio.ts (Mic via public/audio/capture-worklet.js -> PCM16 16 kHz 640 B
  frames; Player 24 kHz scheduler, 100 ms jitter, drops utterance <= interrupted, sends `played`; RMS meters),
  session.svelte.ts (ticket -> WS, states w/ 500 ms interrupted hold, captions, mute, PTT, say, notices, wipe,
  receipt-missing 3 s, network drop, teardown on hangup/route change/pagehide), Absolution.svelte.
- Screens: Call, Personas, Voices, The Vow, Engines, SignIn, NotFound. Home placeholder removed.
- vite proxy has ws: true (call socket through dev/preview).
- Tests: tests/e2e/fakeCall.ts (page.routeWebSocket fake), call/personas/voices/engines-vow/shell/auth/a11y specs
  (28). tests/integration/smoke.spec.ts: walks all screens, creates+deletes a persona, one sim call via say,
  switches to sim and back if the server was local. PASSED once against api/target/debug binary (sim, scratch DB).
Last green: svelte-check 0/0, lint clean, build ok, e2e 28/28 (one unexplained fill timeout seen in 1 of 6 runs).
Screenshot critique: 2 rounds on Call vs mockup done (ring B rotation fixed, in-call cards no longer dimmed).
Next: nothing required. Possible polish: phone nav scrolls horizontally at 390 px.
