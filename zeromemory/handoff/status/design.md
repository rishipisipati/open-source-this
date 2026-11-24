# Design lane status
DONE: web/src/tokens.css (brand tokens, light+dark, fonts, --u-aura-*, motion tokens); handoff/design/spec.md (107 lines); mockup-call.html + mockup-call-dark.png / -light.png (1440x900 @2x, 2 critique rounds done); design/fonts/ (3 latin woff2 for the mockup only).
NOT STARTED / out of scope: Logo.svelte swap (Frontend: ring + ember disc + dark slit per spec 2), Vessel.svelte (Frontend, spec 3).
Fonts to install (web/): @fontsource-variable/fraunces (import .../full.css), @fontsource-variable/instrument-sans, @fontsource-variable/jetbrains-mono.
Contrast (WCAG 2, script): all 24 combos (ink, ink-2, ink-3, accent-ink on bg, surface, surface-2, light and dark) >= 4.5:1, 0 failures.
Also: ink-inverse on accent 5.56 light / 7.48 dark; accent-ink on accent-soft 7.06 / 8.97; focus on bg 5.94 / 9.54; ok/warn/danger on surface >= 5.65.
Minimum among required pairs: light ink-3 on surface-2 = 5.78. Re-run: node scratchpad contrast script reads tokens.css.
Next: nothing blocking. Replacement only needs to handle review feedback.
