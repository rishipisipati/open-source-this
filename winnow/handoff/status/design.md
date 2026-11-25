# DESIGN status
- Done: handoff/design/spec.md (brand, colour rules, components, 6 screens with data needs, contrast table),
  web/src/tokens.css (values replaced, names kept; ADDED one token `--font-read` in @theme for the document pane),
  web/src/lib/components/Logo.svelte (winnowing-basket mark, lowercase wordmark),
  handoff/design/mockup.html (Review) + mockup-light.png / mockup-dark.png (1440x900, dsf 1),
  handoff/design/contrast.mjs (80/80 pairs >= 4.5:1 both themes).
- Coding-state token mapping (no new colour tokens): Responsive ok/ok-soft, Not responsive ink-2/surface-3,
  Privileged chart-4/info-soft, Hot warn/warn-soft, Uncoded ink-3 + dashed line-strong. danger = system errors.
- Last green check: `node handoff/design/contrast.mjs` exit 0.
- Not started / stubbed: none. 1 critique round done on mockup (queue overflow fixed).
- Playwright for renders lives in the session scratchpad (playwright@1.63 + chromium-headless-shell installed in ~/Library/Caches/ms-playwright).
