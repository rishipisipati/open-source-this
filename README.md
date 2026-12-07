# Open Source This

An experiment in rebuilding existing enterprise software as open-source reworks, written almost entirely by an LLM.

Each folder here is a working, self-hostable app built from an existing commercial product. The goal isn't a pixel-perfect copy. Each rework rebuilds the core workflow people pay for, then tries to improve on it: faster, local-first, more transparent, easier to extend.

## Why

I mainly want to learn **how far LLMs can be pushed toward professional-grade software**. That means more than demos: real products with a real front end, a real backend, tests, Docker and deployment docs. Every project asks the same question: if you give a model one shot at a real product category, how close does it get to something you'd ship?

What I'm watching for:

- **Product judgment:** Can it work out what users actually pay for and cut scope to a slice that's actually good?
- **Design quality:** Does the UI feel deliberate and distinctive, or generic and templated?
- **Engineering quality:** Does it type-check, test cleanly and lint without warnings? Does it hold up under scripted interaction?
- **Self-critique:** Does it screenshot its own work, catch what's wrong and fix it before calling it done?
- **Honesty:** Does it say what's rough, what wasn't verified and what's next?

The goal is to see how far I can push my 20$ Claude Pro subscription. 
## How each project is made

Each project is built in a single automated run:

1. **Pick a product.** The run takes one company and checks that it has a real software product people use, as opposed to a service, hardware or a marketplace whose value is the network. It also checks that the core workflow can be shown with seed data or public data, and that nothing makes it illegal to run for real: no moving money, no licensed content, no regulated advice.
2. **Write a concept.** It studies the product, defines the core experience and commits to 2–3 concrete ways the open-source version will be *better*.
3. **Build it.** The front end is Svelte 5 + TypeScript + Tailwind. When the product needs persistence, sync or feeds, the back end is Rust (Axum + Tokio + SQLite). Every project includes `docker-compose.yml`, a README and step-by-step AWS deployment docs.
4. **Repeat until it's ready to show.** The run builds, tests, screenshots each flow in a headless browser, critiques what it sees, fixes it and repeats.
5. **Ship it here** as a self-contained folder.

## Projects

| Project | Category it reworks | What's different |
|---|---|---|
| [**Sluice**](sluice/) | Low-code business process automation | A canvas process designer you can simulate instantly in the browser, plus a small Rust engine that runs processes with a shared task inbox |
| [**Porchlight**](porchlight/) | Short-term-rental property management | A drag-and-drop multi-property calendar with live conflict checks, a single guest inbox with template previews, and open iCal channel sync |
| [**Shiftloom**](shiftloom/) | Workforce management for hourly teams | Demand forecast → staffing needs → an auto-scheduler that explains each shift → a drag-and-drop board with live labor-rule checks and a calendar feed for every employee |
| [**Tranche**](tranche/) | Equity management / cap tables | A dated, append-only ownership ledger you can scrub to any date, a live round modeler and exit waterfall where every number can show its math step by step, exact-fraction engine (Rust + mirrored TS), Postgres |
| [**Muster**](muster/) | Remote monitoring & management (RMM) for MSP/IT fleets | A live fleet health grid driven by a built-in 240-device simulator, alerts that show the samples and hysteresis behind them, and patch rings with an automatic circuit breaker; Rust + Svelte 5 + Postgres |
| [Lintel](lintel/) | Workforce identity & sign-on policy consoles | Draft policies preview their impact on the whole directory × every app before publish; every decision (simulator, heatmap, real OIDC sign-in) carries an explainable trace; versioned policy-as-data, self-hosted |
| [**Cairn**](cairn/) | K–12 adaptive assessment & progress monitoring | An explainable Rasch adaptive math screener with a live, replayable ability trace and a built-in simulated student, an open item bank generated from templates, local norms with editable tier cuts (live impact preview), and growth charts whose decision rule says which rule fired; Rust + Svelte 5 + Postgres |
| [**Coffer**](coffer/) | Enterprise content clouds / secure file sharing & governance | Governs files in place in a bucket you own (nothing migrates); a Reach map shows what any person, guest, group or AI agent can reach and why, with drag-to-grant blast-radius previews; agents are scoped principals whose every query leaves a receipt of what was returned and withheld; Rust + Svelte 5 + Postgres |
| [**Ullage**](ullage/) | Fuel supply & dispatch for fuel retailers/wholesalers | A drag-and-drop dispatch board where every move is re-checked live (runout, compartment ullage fit, shift hours, landed $/gal), explainable best-buy ranking by landed cost under contract allocations, and a built-in deterministic tank/price simulator; Rust + Svelte 5 + Postgres |
| [**Church of Zero Memory**](zeromemory/) | Real-time AI voice-agent apps (talk to personas with expressive avatars and many voices) | Fully local (Ollama, Whisper, Pocket TTS streaming speech). Every call is wiped from RAM the moment it ends and returns a counts-only wipe receipt; no transcript can be stored by construction, enforced by privacy tests; a sim engine demos it with no models |
| [**Winnow**](winnow/) | Legal e-discovery review | Your evidence stays in your own Postgres and disk with no per-gigabyte fees; email threads, exact and near-duplicates and privilege suggestions each show why; a prioritized review queue with a built-in recall check you can defend; Rust + Tantivy + Svelte 5 + Postgres |
| [**Hashmark**](hashmark/) | Sports video analysis (live coding + timeline) | Browser-based and self-hosted, footage stays on your disk; hotkey coding on a multi-lane timeline with server-normalised instances; every matrix cell and sorter result explains itself; a built-in match simulator with ground truth that scores your coding (precision/recall/offset) to train analysts; Rust + Svelte 5 + Postgres |
| [**Switchyard**](switchyard/) | Lifecycle messaging / journey builder | Live dry-run of your unsaved journey against your real profiles and last 14 days of events; every branch, suppression and quiet-hours deferral explains itself per profile; one Rust engine for simulation and the live runner, holdout uplift with a confidence interval; Rust + Svelte 5 + Postgres |
| [**Wayfold**](wayfold/) | Trip planning & intent-driven travel search for travel brands | Explainable ranking of your own inventory (per-traveler score breakdowns), a drag-and-drop day timeline where every move is re-checked live by the server (hours, travel time, budget, pace), and a group solver that makes the least-happy traveler happier first; Rust + Svelte 5 + Postgres |
| [**Gatecrash**](gatecrash/) | Quiz & flashcard study apps (original game) | An adaptive quiz played as a low-poly motorcycle ride: steer into the gate with the right answer and throttle through. Classic is an endless ride with pips and rematch gates; Speedrun clears a whole bank against a server-kept clock with splits, a PB ghost, medals and fluency tracking (New → Fluent → Locked in); import your own CSV/JSON banks; Rust + three.js + Svelte 5 + Postgres |
| [**Seedline**](seedline/) | Social-commerce affiliate programs (creator outreach, sample requests, creator CRM) | Explainable sample auto-approve rules: every verdict shows each condition's actual value, and editing a draft replays it live against the last 90 days of requests (spend, GMV, ROI delta, every creator whose verdict would flip); honest per-creator ROI (COGS + shipping + commission vs attributed GMV); keyboard-first triage inbox; deterministic shop simulator; Rust + Svelte 5 + Postgres |
| [**Plumbline**](plumbline/) | Certification exam development & computer-based testing | A form builder that evaluates the unsaved draft live (blueprint coverage, projected KR-20, pass rate at the cut) with explainable auto-fill, an in-browser timed player, and item analysis where every statistic shows its formula and inputs |
| [**Locus**](locus/) | Online graphing calculators (embeddable, licensed to test platforms) | Every root, extremum, intersection and regression shows how it was found (method, bracket, iterations, residual); share links and embeds carry assessment profiles (View/Explore, features turned off) enforced by the engine itself, not just hidden; version history with ghosted overlay diff; the math engine is an open, documented HTTP API; Rust + Svelte 5 + Postgres |
| [**Heisen**](heisen/) | Flaky-test detection & quarantine for CI | Calls a test flaky only with proof (a pass and a fail on the same commit, shown as the exact run pair) and tells it apart from a genuinely broken test; quarantines carry an owner and expire; a live policy simulator shows tests quarantined, re-runs saved and the real failures a policy would hide; JUnit ingest + CI quarantine API; Rust + Svelte 5 + Postgres |

Every project runs the same way:

```bash
cd <project>
docker compose up --build
```

Each project's README has the port, local dev instructions, screenshots and architecture notes.

## Ground rules

- **No copying.** Each project gets an original name and visual identity. No logos, branding, copy or proprietary assets from the products that inspired them. Each one is described as "an open-source alternative inspired by *a category*", not as a clone of a named product.
- **Not affiliated** with any of the companies whose products inspired these reworks.
- **Demo data is fictional.** Sample businesses, people and history are generated.
- **Built by an LLM, reviewed by a human.** Treat these as strong prototypes, not audited production software. Each README lists what's still rough.

## License

Every project is MIT-licensed. See the `LICENSE` file in each folder.
