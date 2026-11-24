# design status
- DONE: web/src/tokens.css, handoff/design/spec.md (93 lines), mockup.html, mockup-light.png, mockup-dark.png (1440x900 @2x)
- IN PROGRESS: none
- NOT STARTED: none
- Last green check: mockup rendered in light+dark and visually reviewed (1 critique round applied: lane height, popover placement)
- Generator scratch: /tmp/design-scratch/{gen.js,mock.css,shot.js} (may be gone; mockup.html is the source of truth)
- Notes: mockup uses fallback fonts if @fontsource not installed; tokens.css uses `@theme inline` for colors referencing --u-* vars.
- Next: devs import tokens.css after `@import "tailwindcss"`; implement per spec.md.
