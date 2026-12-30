# Open Source This

This repo is an experiment. I take a piece of commercial software, usually something enterprise teams pay a lot per seat for, and have an LLM rebuild it as a self-hostable open-source app. Almost all of the code and docs here were written by the model. I pick the targets, review the results and commit them.

Nothing here is a pixel-for-pixel copy. Each project rebuilds the part of the product people actually pay for and then tries to do one or two things better than the original. Usually that means it runs on your own machine, shows its work, or lets you try out a change before you commit to it.

## Why

Mostly I want to find out how close an LLM can get to software I'd actually ship. A demo that looks good in a screenshot isn't enough. I want a real frontend and backend, tests that pass, a linter with nothing to complain about, Docker, and deployment docs someone could follow.

Here's what I look at in each one:

- Does it figure out what customers are really paying for, and cut the scope down to a slice that's good rather than a broad one that's thin?
- Does the UI look like someone designed it, or like a template?
- Does it type-check, pass its tests and lint clean? Does it survive being clicked through by a script?
- Does it screenshot its own work, notice what's off and fix it before saying it's done?
- Is it upfront about what's rough, what it couldn't verify and what should come next?

I'm also curious how far I can stretch a $20 Claude Pro subscription.

## How a project gets made

Each project comes out of one automated run.

1. **Pick a product.** The run starts from a company and checks that there's a real piece of software to rebuild. A service, a hardware business or a marketplace that only works because of its network doesn't count. It also checks that the core workflow can be shown with seed data or public data, and that running it for real wouldn't need anything off-limits: no moving money, no licensed content, no regulated advice.
2. **Write a brief.** The model studies the product, works out the core experience and commits to a couple of concrete ways the open-source version should be better.
3. **Build it.** The frontend is Svelte 5, TypeScript and Tailwind. The backend is Rust with Axum. The first few projects used SQLite, and everything since Tranche uses Postgres. Every project ships with a `docker-compose.yml`, a README and a step-by-step AWS deployment guide.
4. **Check it.** The run builds the project, runs the tests, clicks through every screen in a headless browser, looks at the screenshots, fixes what it doesn't like and goes around again.
5. **Drop it here** as a self-contained folder.

## Projects

| Project | What it reworks | What's different about it |
|---|---|---|
| [**Sluice**](sluice/) | Low-code business process automation | You draw a process on a canvas and can run it right there in the browser. A small Rust engine runs it for real, with a shared task inbox. |
| [**Porchlight**](porchlight/) | Short-term-rental property management | One drag-and-drop calendar across all your properties that catches double bookings as you move things, plus a single guest inbox and plain iCal sync. |
| [**Shiftloom**](shiftloom/) | Workforce scheduling for hourly teams | It goes from a demand forecast to a full schedule and tells you why each shift is there. Drag a shift and labor rules are re-checked on the spot. Every employee gets a calendar feed. |
| [**Tranche**](tranche/) | Cap tables and equity management | Ownership is a dated ledger you can rewind to any day. Model a round or an exit and any number will show you the math behind it. |
| [**Muster**](muster/) | Remote monitoring for IT fleets | A live health grid fed by a built-in 240-device simulator. Each alert shows the samples that set it off. Patch rollouts stop themselves when too many machines fail. |
| [**Lintel**](lintel/) | Workforce sign-on and access policies | Before you publish a policy change, it shows you who in the directory would gain or lose access to which apps. Every sign-in decision can be traced back to the rule that made it. |
| [**Cairn**](cairn/) | Adaptive math screening for K–6 | An adaptive math screener where you can replay how it settled on a student's level, with a simulated student for demos. It also has growth charts that say which decision rule they applied. |
| [**Coffer**](coffer/) | Enterprise file sharing and governance | It governs files where they already sit, in a bucket you own. A map shows who and what can reach each file, and AI agents get scoped access with a record of every query. |
| [**Ullage**](ullage/) | Fuel supply and dispatch | A dispatch board that re-checks each load as you drag it: will the tank run dry, does it fit, is the driver over hours, what does it cost per gallon. A tank and price simulator is built in. |
| [**Church of Zero Memory**](zeromemory/) | Real-time AI voice agents | Talk to voice personas that run entirely on your machine. Each call is wiped from memory the moment it ends, and tests check that no transcript can be saved. |
| [**Winnow**](winnow/) | Legal e-discovery review | Your evidence stays on your own Postgres and disk with no per-gigabyte fees. Threads, near-duplicates and privilege flags all show their reasoning, and a built-in recall check gives you a number to stand behind when you stop reviewing. |
| [**Hashmark**](hashmark/) | Sports video analysis | Tag game footage with hotkeys on a multi-lane timeline in the browser. A match simulator with known answers grades your tagging, which makes it useful for training analysts. |
| [**Switchyard**](switchyard/) | Lifecycle messaging journeys | Test-run a journey you haven't saved yet against your real customers and the last two weeks of events, and see why each person went down each branch. |
| [**Wayfold**](wayfold/) | Trip planning for travel brands | Drag stops around a day plan and the server re-checks opening hours, travel time and budget. For groups, it makes the least happy traveler happier first. |
| [**Gatecrash**](gatecrash/) | Quiz and flashcard study (original game) | An adaptive quiz you play on a low-poly motorcycle, steering into the gate with the right answer. Speedrun mode races a whole question bank against the clock. |
| [**Seedline**](seedline/) | Creator affiliate programs for social commerce | Edit your sample auto-approve rules and see how they would have played out over the last 90 days before you save. It also shows each creator's real ROI once samples and shipping are counted. |
| [**Plumbline**](plumbline/) | Certification exam development | Build an exam form and watch blueprint coverage, reliability and pass rate update as you go. Then deliver it in a timed browser player and analyze every item afterwards. |
| [**Locus**](locus/) | Online graphing calculators | Every root, intersection and regression tells you how it was found. Embeds can lock features for exams, and the engine enforces that instead of just hiding buttons. |
| [**Heisen**](heisen/) | Flaky-test detection for CI | A test is only called flaky when it passed and failed on the same commit, and you can see both runs. Quarantines have an owner and expire (after 14 days by default). |
| [**Fogline**](fogline/) | Dota 2 match analysis and live-game companions | Runs on your own machine and records your games through Dota's official game state feed. A review timeline you can scrub second by second, where every flagged moment shows its numbers, and trends that compare you with your own past games instead of a global average. |
| [**Stile**](stile/) | Step-based math tutoring with a live teacher view | Every algebra line a student types is checked for equivalence, so any valid path counts, and wrong lines get a message about the specific mistake. Mastery bars open the knowledge-tracing math behind them, and a simulated classroom drives the live view. |
| [**Placet**](placet/) | Prior-authorization review for health plans | Every criterion the engine checks links to the exact sentence it came from, and select-and-press-a-key adds evidence with a live re-check. Policies are versioned trees you can replay against open cases before publishing. The engine never denies; only a physician can. |
| [**Tells**](tells/) | Personal data exports from social and messaging apps | Drop in your Facebook, Instagram, Messenger and WhatsApp exports and see your own habits: who you text first, who drifted, and the platform's interest guesses next to what you actually liked. Everything runs in the browser in a Rust/WASM worker; the page can't make network requests, and tests check that a wipe leaves nothing behind. |

Every web project starts the same way (the VR projects are [below](#vr)):

```bash
cd <project>
docker compose up --build
```

Each project's README has the port, the demo login, how to run it without Docker, screenshots and notes on how it's put together.

## VR

Same experiment, different medium: can an LLM build a VR game that's actually fun to play and teaches something real? Breakpoint and Fieldhouse are native Unity projects for Meta Quest. Gatecrash is one of the web apps above, with an added WebXR mode.

| Project | What it is | Stack | Runs on |
|---|---|---|---|
| [**Breakpoint VR**](breakpoint-vr/) | A first-person boss rush built on posture duels. Deflect on the chime, physically duck red sweeps and sidestep thrusts, then break the boss's guard for a deathblow. | Unity 6, URP, OpenXR, Input System | Quest (standalone or Link), or mouse and keyboard |
| [**Fieldhouse VR**](fieldhouse-vr/) | Sports training with two skills: swinging a bat and shooting a basketball. Every rep is measured (exit velocity, timing in ms, entry angle, depth) and the coach gives you one fix. Simulated players over a lossy network join you for a Home Run Derby or Around the World. | Unity 6, URP, OpenXR, Input System | Quest (standalone or Link), or mouse and keyboard |
| [**Gatecrash**](gatecrash/) | The adaptive quiz on a motorcycle, played first person in a headset, with the question on the dashboard. | Svelte, Three.js, WebXR | Quest Browser (`npm run dev:vr`), or any browser |

The Unity projects work differently from the web apps:

- **No Docker.** You need Unity 6000.0.x. Each project has a `RUN_ON_WINDOWS.md` that walks through installing Unity, a headless setup and build, playing over Quest Link and building to a Quest.
- **No imported assets.** Venues, meshes, textures, animation and audio are all generated in code at startup. The repo holds only scripts and project settings.
- **Desktop mode.** With no headset connected, each game runs with mouse and keyboard. That's how the runs verify their work: they build a player, run it with dev switches (`-shots`, plus `-auto` in Fieldhouse) and look at the screenshots.
- **Headsets are human-only.** A run can't put on a headset, so VR feel, comfort and Quest performance are checked by a person. Each README says what hasn't been tested.

## Ground rules

- Every project has its own name and look. Nothing is copied from the products that inspired them: no logos, branding, copy or other assets. Each one is described as an open-source alternative inspired by a category of software, never as a clone of a specific product.
- None of this is affiliated with the companies whose products inspired it.
- All demo data is made up. The businesses, people and history are generated.
- An LLM wrote these and a human reviewed them. Treat them as solid prototypes rather than audited production software. Each README has a "Known gaps" section that says what's still rough.

## License

Every project is MIT-licensed. See the `LICENSE` file in each folder.
