# design status
DONE: web/src/tokens.css; design/spec.md (67 lines); design/mockup.html; mockup-light.png, mockup-dark.png (1440x900 @2x).
Last green check: Playwright render of mockup both themes, visually critiqued (1 fix round: dark fg bug in tokens.css, layout overflow).
NOT DONE: tokens.css not run through a real Tailwind 4 build (no web/ project yet); fonts not installed in mockup (falls back to system stack).
Next: frontend agent installs @fontsource-variable/{hanken-grotesk,bricolage-grotesque,jetbrains-mono}, imports tokens.css after tailwindcss, adds inline theme script (localStorage pl-theme, .dark/.light on <html>).
