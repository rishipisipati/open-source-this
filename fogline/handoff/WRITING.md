# How to write the docs in this repo

Rishi's feedback: the READMEs read as machine-written. Correct, but dull, and full of the same tics in every project. This guide fixes that, for rewrites and for every new project.

## Voice

Write like a senior engineer showing a side project to a peer: plain words, a little dry, confident without selling. Use contractions. Vary sentence length. A short sentence is fine. So is a long one that walks through a real example, as long as it earns the length.

Open with the problem as a moment someone has lived through ("It's 4:50 on a Friday and the build is red again"), not with a slogan. Then say plainly what the thing is and who it's for.

Show, don't label. A concrete example beats an adjective every time. Don't write "explainable rules". Write "click any verdict and it shows which rule fired and the creator's actual numbers next to each threshold."

Use "you" for instructions. "I" is allowed in the short "why" paragraph (it's Rishi's repo and his voice). Don't use "we".

Prefer prose to bullets when the points connect. Use a list when the reader will scan it: commands, known gaps, a feature list without commentary.

## The tics to cut

These are what make the docs read as generated. Treat each as a hard limit per README.

- **"X, not Y" antitheses.** Includes "not just X, but Y", "isn't X. It's Y.", "X over Y", and "evidence, not a score". At most one per README, and only if it's the clearest way to say it.
- **Em dashes.** At most two per README. Use periods, commas, colons or parentheses.
- **Bold lead-ins on list items** ("**Quarantines expire.** Every quarantine…"). Bold is for UI labels and genuine warnings. Expect a handful per README at most.
- **Taglines.** No bold one-liner under the title, and no headings like "What's different" or "Where it's better than the paid tools". Normal headings are fine: "Why", "What it does", "Running it", "How it's built", "Tests", "Known gaps".
- **Reflexive triplets.** Don't list three adjectives or three parallel clauses by default. Two is fine. One is often better.
- **Buzzwords and house jargon:** explainable, honest, deterministic (fine in a technical sentence about seeds), first-class, seamless, robust, powerful, signature (interaction), by construction, out of the box, single source of truth, leverage, unlock, streamline, empower, delve. Never use internal process words: lane, handoff, scope box, "the contract" (say "the OpenAPI spec").
- **Tildes in prose.** Write "about 450 tests", not "~450 tests". Tildes are fine inside code blocks and tables.
- **Wrap-up sentences** that restate the paragraph, and filler like "It's worth noting", "In short", "Simply" or "Just".
- **Self-praise** ("carefully", "beautiful", "honest ROI"). Describe what it does and let the reader judge.
- **Over-precise numbers that don't matter** ("~3 ms server time" in a feature pitch). Keep a number when it changes the reader's understanding. Exact counts belong in the tests section.

## Keep exactly

Every command, port, URL, credential, env var, path, image link, file name and test count stays byte-for-byte. Never invent a feature, number or claim, and never drop a known gap. If the original says something wasn't verified, the rewrite says so too.

## Shape of a project README

1. Title, then one plain paragraph covering what it is, who it's for, and that it's an open-source alternative inspired by *a category* (no company names).
2. Hero screenshot.
3. **Why**: the problem in a few sentences, ideally a small scene.
4. **What it does**: the main screens or ideas, with concrete examples. This is where the improvements over the paid tools go, phrased as what you can do.
5. Remaining screenshots.
6. **Running it**: Docker, then native.
7. **How it's built**: short.
8. **Tests**.
9. **Known gaps**.
10. License.

Aim for the same length as the original or shorter. Proofread: no typos, no grammar slips, consistent spelling (American English).
