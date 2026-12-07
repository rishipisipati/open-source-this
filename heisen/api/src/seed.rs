//! Deterministic demo data: project `acme/monorepo` with planted stories.
//!
//! Everything comes from one seeded ChaCha RNG and is laid out relative to an anchor time
//! (start time rounded down to the minute), so the same stories land on the same relative
//! days on every seed: "expires tomorrow" is always tomorrow.
//!
//! Planted stories (see `planted()`):
//! * timing-dependent flakes that fail more on slow runners (and take longer),
//! * an order-dependent flake that fails only when the run shuffles test order,
//! * `billing/invoice.spec.ts › renders tax lines for EU customers` broke 21 days ago and
//!   was fixed 4 days later (broken, never flaky),
//! * `search/indexer.test.ts › reindexes after schema change` was quarantined by hand as
//!   flaky and then really broke 6 days ago: the quarantine hides it (non-zero policy risk),
//! * an expired quarantine, one expiring tomorrow, policy-created quarantines,
//! * 6 owners (people and teams) plus unassigned tests.

use std::collections::HashMap;

use chrono::{DateTime, Duration, DurationRound, Utc};
use engine::Outcome;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use sqlx::{PgConnection, PgPool};

use crate::auth::{hash_password, token_prefix};
use crate::recompute;
use crate::util::{random_base62, sha256, truncate};

const DAY: i64 = 86_400;
pub const DEMO_PROJECT_SLUG: &str = "acme-monorepo";
const RESULT_BATCH: usize = 20_000;

#[derive(Debug, Clone)]
pub struct SeedOptions {
    pub rng_seed: u64,
    pub days: i64,
    pub runs_per_day: u32,
    pub tests_per_suite: usize,
    pub admin_email: String,
    pub admin_password: String,
    pub ingest_token: Option<String>,
}

impl SeedOptions {
    /// The demo: ~450 tests, 12 suites, ~270 runs over 90 days, ~130k results.
    pub fn demo(admin_email: &str, admin_password: &str, ingest_token: Option<String>) -> Self {
        Self {
            rng_seed: 0x4845_4953_454e, // "HEISEN"
            days: 90,
            runs_per_day: 3,
            tests_per_suite: 38,
            admin_email: admin_email.to_string(),
            admin_password: admin_password.to_string(),
            ingest_token,
        }
    }

    /// A small dataset with the same stories, for integration tests.
    pub fn small(admin_email: &str, admin_password: &str) -> Self {
        Self {
            days: 30,
            runs_per_day: 2,
            tests_per_suite: 6,
            ..Self::demo(admin_email, admin_password, None)
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum SeedError {
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error("admin password rejected: {0}")]
    Password(#[from] crate::auth::PasswordError),
}

#[derive(Debug, Clone, Copy)]
enum Behavior {
    Stable,
    AlwaysSkip,
    /// Fails with probability `p` while `from <= t < to` (seconds relative to anchor).
    Flaky {
        p: f64,
        from: i64,
        to: i64,
    },
    /// Fails with `base * slowness^k`.
    Timing {
        base: f64,
        k: f64,
    },
    OrderDependent,
    /// Fails every attempt on commits created while `from <= t < to` (broken by commit X,
    /// fixed by a later commit).
    Broken {
        from: i64,
        to: i64,
    },
    /// Timing-flaky, then fails every attempt on commits created from `broke_at` on.
    HiddenRegression {
        broke_at: i64,
    },
}

#[derive(Debug, Clone)]
struct TestSpec {
    suite: &'static str,
    name: String,
    owner: Option<&'static str>,
    behavior: Behavior,
    base_ms: f64,
}

const OWNERS: [&str; 6] = [
    "maya",
    "jonas",
    "priya",
    "devon",
    "team-payments",
    "team-search",
];

const SUITES: [(&str, &str, &[&str]); 12] = [
    (
        "checkout/coupon.spec.ts",
        "maya",
        &[
            "coupon",
            "discount banner",
            "promo code field",
            "cart total",
            "gift card",
        ],
    ),
    (
        "checkout/cart.spec.ts",
        "maya",
        &[
            "cart",
            "line items",
            "quantity stepper",
            "saved cart",
            "mini cart",
        ],
    ),
    (
        "billing/invoice.spec.ts",
        "team-payments",
        &[
            "invoice",
            "tax lines",
            "VAT summary",
            "invoice PDF",
            "credit note",
        ],
    ),
    (
        "billing/refunds.test.ts",
        "team-payments",
        &[
            "refund",
            "partial refund",
            "chargeback",
            "refund email",
            "ledger entry",
        ],
    ),
    (
        "search/indexer.test.ts",
        "team-search",
        &[
            "index",
            "mapping",
            "bulk reindex",
            "synonyms",
            "index alias",
        ],
    ),
    (
        "search/query.test.ts",
        "team-search",
        &[
            "query",
            "facets",
            "autocomplete",
            "typo tolerance",
            "ranking",
        ],
    ),
    (
        "auth/session.test.ts",
        "jonas",
        &[
            "session",
            "refresh token",
            "login form",
            "password reset",
            "2FA prompt",
        ],
    ),
    (
        "notifications/email.test.ts",
        "jonas",
        &[
            "digest",
            "template",
            "unsubscribe link",
            "bounce handler",
            "email queue",
        ],
    ),
    (
        "inventory/stock.test.ts",
        "priya",
        &[
            "stock level",
            "reservation",
            "warehouse sync",
            "backorder",
            "SKU import",
        ],
    ),
    (
        "shipping/rates.test.ts",
        "priya",
        &[
            "carrier quote",
            "rate table",
            "free shipping rule",
            "label",
            "address check",
        ],
    ),
    (
        "admin/users.spec.ts",
        "devon",
        &[
            "user table",
            "role editor",
            "invite flow",
            "audit log",
            "bulk import",
        ],
    ),
    (
        "reports/export.test.ts",
        "devon",
        &[
            "CSV export",
            "revenue report",
            "date filter",
            "scheduled report",
            "chart",
        ],
    ),
];

const VERBS: [&str; 12] = [
    "renders",
    "validates",
    "updates",
    "rejects invalid",
    "loads",
    "saves",
    "paginates",
    "filters",
    "sorts",
    "caches",
    "syncs",
    "recalculates",
];
const QUALIFIERS: [&str; 10] = [
    "for guest users",
    "after refresh",
    "on mobile viewport",
    "with empty state",
    "when offline",
    "for EU customers",
    "with feature flag on",
    "after retry",
    "in dark mode",
    "for admins",
];

/// (suite index, name, owner override, behavior builder)
fn planted(days: i64) -> Vec<(usize, &'static str, Option<&'static str>, Behavior)> {
    let d = |n: i64| -n * DAY;
    let horizon = d(days + 1);
    vec![
        (
            0,
            "applies coupon after cart refresh",
            Some("maya"),
            Behavior::Timing { base: 0.05, k: 3.0 },
        ),
        (
            1,
            "keeps items after session refresh",
            Some("maya"),
            Behavior::OrderDependent,
        ),
        (
            2,
            "renders tax lines for EU customers",
            Some("team-payments"),
            Behavior::Broken {
                from: d(21),
                to: d(17),
            },
        ),
        (
            4,
            "reindexes after schema change",
            Some("team-search"),
            Behavior::HiddenRegression { broke_at: d(6) },
        ),
        (
            7,
            "sends digest at midnight UTC",
            Some("jonas"),
            Behavior::Flaky {
                p: 0.15,
                from: horizon,
                to: 0,
            },
        ),
        (
            5,
            "returns facets within latency budget",
            None,
            Behavior::Timing {
                base: 0.035,
                k: 3.2,
            },
        ),
        (
            10,
            "paginates user table after bulk import",
            Some("devon"),
            Behavior::Timing { base: 0.04, k: 2.5 },
        ),
        (
            11,
            "exports CSV for 10k rows",
            Some("devon"),
            Behavior::Timing { base: 0.03, k: 3.0 },
        ),
        (
            9,
            "fetches carrier quotes in parallel",
            None,
            Behavior::Timing {
                base: 0.045,
                k: 2.0,
            },
        ),
        (
            6,
            "refreshes token before expiry",
            Some("jonas"),
            Behavior::Timing { base: 0.03, k: 2.5 },
        ),
        (
            8,
            "reserves stock under concurrent checkouts",
            Some("priya"),
            Behavior::Flaky {
                p: 0.2,
                from: horizon,
                to: 0,
            },
        ),
        (
            3,
            "posts refund to ledger exactly once",
            Some("team-payments"),
            Behavior::Flaky {
                p: 0.12,
                from: horizon,
                to: 0,
            },
        ),
        (
            5,
            "highlights matches in autocomplete",
            None,
            Behavior::Flaky {
                p: 0.18,
                from: d(20),
                to: 0,
            },
        ),
        (
            1,
            "merges guest cart on login",
            Some("maya"),
            Behavior::Flaky {
                p: 0.1,
                from: horizon,
                to: 0,
            },
        ),
        (
            9,
            "caches rate table between requests",
            Some("priya"),
            Behavior::Flaky {
                p: 0.08,
                from: horizon,
                to: d(40),
            },
        ),
        (
            10,
            "invites user with custom role",
            None,
            Behavior::Flaky {
                p: 0.06,
                from: horizon,
                to: 0,
            },
        ),
        (
            6,
            "rotates refresh token",
            Some("jonas"),
            Behavior::Flaky {
                p: 0.05,
                from: horizon,
                to: d(30),
            },
        ),
        (
            3,
            "sends refund email in customer locale",
            None,
            Behavior::Flaky {
                p: 0.04,
                from: d(45),
                to: 0,
            },
        ),
        (
            8,
            "syncs warehouse counts nightly",
            Some("priya"),
            Behavior::Flaky {
                p: 0.07,
                from: horizon,
                to: 0,
            },
        ),
        (
            11,
            "schedules weekly revenue report",
            Some("devon"),
            Behavior::Flaky {
                p: 0.09,
                from: d(12),
                to: 0,
            },
        ),
        (
            4,
            "updates index alias atomically",
            Some("team-search"),
            Behavior::Flaky {
                p: 0.05,
                from: horizon,
                to: 0,
            },
        ),
        (
            0,
            "shows discount banner for returning users",
            Some("maya"),
            Behavior::Flaky {
                p: 0.03,
                from: horizon,
                to: 0,
            },
        ),
        (
            7,
            "renders unsubscribe link in footer",
            None,
            Behavior::Flaky {
                p: 0.11,
                from: horizon,
                to: d(25),
            },
        ),
        (
            11,
            "generates PDF with charts",
            Some("devon"),
            Behavior::AlwaysSkip,
        ),
        (
            2,
            "renders invoice in right-to-left locales",
            None,
            Behavior::AlwaysSkip,
        ),
    ]
}

struct Quarantine {
    test: &'static str,
    owner: Option<&'static str>,
    reason: &'static str,
    source: &'static str,
    created_by: usize,
    created: i64,
    expires: i64,
    released: Option<i64>,
}

fn planted_quarantines() -> Vec<Quarantine> {
    let d = |n: f64| (n * DAY as f64) as i64;
    vec![
        Quarantine {
            test: "applies coupon after cart refresh",
            owner: Some("maya"),
            reason: "Timing-dependent; waits on cart debounce. Fix in CHK-212.",
            source: "manual",
            created_by: 1,
            created: d(-13.0),
            expires: d(0.9),
            released: None,
        },
        Quarantine {
            test: "reindexes after schema change",
            owner: Some("team-search"),
            reason: "Flaky under load on shared runners; tracked in SRCH-88.",
            source: "manual",
            created_by: 2,
            created: d(-9.0),
            expires: d(5.0),
            released: None,
        },
        Quarantine {
            test: "sends digest at midnight UTC",
            owner: Some("jonas"),
            reason: "Clock-dependent around midnight UTC; NOTIF-41.",
            source: "manual",
            created_by: 2,
            created: d(-16.0),
            expires: d(-2.0),
            released: None,
        },
        Quarantine {
            test: "reserves stock under concurrent checkouts",
            owner: Some("priya"),
            reason: "Race on reservation lock; INV-77 in progress.",
            source: "manual",
            created_by: 0,
            created: d(-3.0),
            expires: d(11.0),
            released: None,
        },
        Quarantine {
            test: "posts refund to ledger exactly once",
            owner: Some("team-payments"),
            reason: "Policy: flip >= 10%, >= 2 pairs, 30d",
            source: "policy",
            created_by: 0,
            created: d(-8.0),
            expires: d(6.0),
            released: None,
        },
        Quarantine {
            test: "highlights matches in autocomplete",
            owner: None,
            reason: "Policy: flip >= 10%, >= 2 pairs, 30d",
            source: "policy",
            created_by: 0,
            created: d(-8.0),
            expires: d(6.0),
            released: None,
        },
        Quarantine {
            test: "renders unsubscribe link in footer",
            owner: None,
            reason: "Policy: flip >= 10%, >= 2 pairs, 30d",
            source: "policy",
            created_by: 0,
            created: d(-8.0),
            expires: d(6.0),
            released: None,
        },
        Quarantine {
            test: "rotates refresh token",
            owner: Some("jonas"),
            reason: "Token clock skew; fixed in AUTH-19.",
            source: "manual",
            created_by: 2,
            created: d(-45.0),
            expires: d(-31.0),
            released: Some(d(-30.0)),
        },
    ]
}

/// Box-Muller standard normal.
fn normal(rng: &mut ChaCha8Rng) -> f64 {
    let u1: f64 = rng.gen_range(f64::EPSILON..1.0);
    let u2: f64 = rng.gen();
    (-2.0 * u1.ln()).sqrt() * (2.0 * std::f64::consts::PI * u2).cos()
}

fn hex_sha(rng: &mut ChaCha8Rng) -> String {
    (0..40)
        .map(|_| char::from(b"0123456789abcdef"[rng.gen_range(0..16)]))
        .collect()
}

fn build_tests(opts: &SeedOptions, rng: &mut ChaCha8Rng) -> Vec<TestSpec> {
    let mut tests = Vec::new();
    let plants = planted(opts.days);
    for (si, (suite, owner, objects)) in SUITES.iter().enumerate() {
        let mut names: Vec<(String, Option<&'static str>, Behavior)> = plants
            .iter()
            .filter(|p| p.0 == si)
            .map(|p| (p.1.to_string(), p.2, p.3))
            .collect();
        let mut attempts = 0;
        while names.len() < opts.tests_per_suite.max(names.len()) && attempts < 10_000 {
            attempts += 1;
            let name = format!(
                "{} {} {}",
                VERBS[rng.gen_range(0..VERBS.len())],
                objects[rng.gen_range(0..objects.len())],
                QUALIFIERS[rng.gen_range(0..QUALIFIERS.len())]
            );
            if names.iter().any(|n| n.0 == name) {
                continue;
            }
            let roll: f64 = rng.gen();
            let test_owner = if roll < 0.68 {
                Some(*owner)
            } else if roll < 0.78 {
                Some(OWNERS[rng.gen_range(0..OWNERS.len())])
            } else {
                None
            };
            names.push((name, test_owner, Behavior::Stable));
        }
        for (name, test_owner, behavior) in names {
            let base_ms = (5.5 + 1.1 * normal(rng)).exp().clamp(20.0, 12_000.0);
            tests.push(TestSpec {
                suite,
                name,
                owner: test_owner,
                behavior,
                base_ms,
            });
        }
    }
    tests
}

struct RunPlan {
    ci_run_id: String,
    sha: String,
    branch: String,
    started: i64,
    attempts: Vec<AttemptPlan>,
}

/// (test index, outcome, duration ms, failure (message, stack))
type PlannedResult = (usize, Outcome, i32, Option<(String, String)>);

struct AttemptPlan {
    received: i64,
    duration_ms: i64,
    results: Vec<PlannedResult>,
}

/// A failure group: normalized text, latest sample message and stack, first/last seen.
struct Group {
    normalized: String,
    message: String,
    stack: String,
    first: i64,
    last: i64,
}

fn failure_message(t: &TestSpec, slowness: f64, rng: &mut ChaCha8Rng) -> (String, String) {
    let slug = t
        .name
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase();
    let file = t.suite.rsplit('/').next().unwrap_or(t.suite);
    let line = 20 + (t.name.len() * 7) % 180;
    let stack = format!(
        "    at Object.<anonymous> (tests/{}:{}:{})\n    at processTicksAndRejections (node:internal/process/task_queues:95:5)",
        t.suite,
        line,
        5 + t.name.len() % 20
    );
    let msg = match t.behavior {
        Behavior::Timing { .. } | Behavior::HiddenRegression { .. } if rng.gen_bool(0.7) => {
            format!(
                "Timeout {}ms exceeded waiting for selector \"[data-test={slug}]\"",
                if slowness > 1.6 { 10_000 } else { 5_000 }
            )
        }
        Behavior::Timing { .. } => format!(
            "expect(locator).toBeVisible() failed: waited {}ms for [data-test={slug}] ({file})",
            (4_000.0 * slowness) as i64
        ),
        Behavior::OrderDependent => format!(
            "expected cart to contain {} items, got 0 (state leaked from 'clears cart on logout')",
            rng.gen_range(2..5)
        ),
        Behavior::Broken { .. } => format!(
            "AssertionError: expected tax line 19.38 EUR, got 19.00 EUR (rate table v{})",
            rng.gen_range(40..44)
        ),
        Behavior::HiddenRegression { .. } => format!(
            "IndexError: mapping for field 'sku_v2' not found in index products_{:08x}",
            rng.gen::<u32>()
        ),
        _ => match rng.gen_range(0..4) {
            0 => format!(
                "connect ECONNREFUSED 127.0.0.1:{}",
                rng.gen_range(5400..5500)
            ),
            1 => format!(
                "expected {} to equal {}",
                rng.gen_range(1..50),
                rng.gen_range(50..99)
            ),
            2 => format!("socket hang up after {}ms", rng.gen_range(900..4000)),
            _ => format!(
                "Error: ETIMEDOUT reading /tmp/heisen-{}/fixture.json",
                rng.gen_range(1000..9999)
            ),
        },
    };
    (msg, stack)
}

fn quarantined_at(quarantines: &[Quarantine], test: &str, t: i64) -> bool {
    quarantines.iter().any(|q| {
        q.test == test && q.created <= t && t < q.expires.min(q.released.unwrap_or(i64::MAX))
    })
}

fn plan_runs(opts: &SeedOptions, tests: &[TestSpec], rng: &mut ChaCha8Rng) -> Vec<RunPlan> {
    const BRANCHES: [&str; 14] = [
        "feat/coupons",
        "fix/tax-rounding",
        "feat/search-v2",
        "chore/deps",
        "feat/bulk-import",
        "fix/session-refresh",
        "feat/carrier-quotes",
        "perf/indexer",
        "feat/csv-export",
        "fix/email-digest",
        "feat/rtl-invoices",
        "refactor/cart-store",
        "feat/audit-log",
        "fix/stock-race",
    ];
    let quarantines = planted_quarantines();
    let mut runs = Vec::new();
    let mut active: Vec<(String, String, i64, i64)> = Vec::new(); // branch, sha, sha born, ends
    let mut next_branch = 0usize;
    let mut ci_id: u64 = 7_712_000_000;
    for day in 0..opts.days {
        let day_start = -(opts.days - day) * DAY;
        let weekday = day % 7;
        let mut n = i64::from(opts.runs_per_day) + rng.gen_range(0..=2);
        if weekday >= 5 {
            n = 1;
        }
        let mut times: Vec<i64> = (0..n)
            .map(|_| day_start + rng.gen_range(8 * 3600..20 * 3600))
            .collect();
        times.sort_unstable();
        for started in times {
            if started > -600 {
                continue;
            }
            active.retain(|b| b.3 > started);
            let (branch, sha, sha_born) = if rng.gen_bool(0.42) {
                ("main".to_string(), hex_sha(rng), started)
            } else {
                if active.is_empty() || (active.len() < 4 && rng.gen_bool(0.2)) {
                    let name = format!(
                        "{}{}",
                        BRANCHES[next_branch % BRANCHES.len()],
                        if next_branch >= BRANCHES.len() {
                            format!("-{}", next_branch / BRANCHES.len() + 1)
                        } else {
                            String::new()
                        }
                    );
                    next_branch += 1;
                    active.push((
                        name,
                        hex_sha(rng),
                        started,
                        started + rng.gen_range(3..10) * DAY,
                    ));
                }
                let i = rng.gen_range(0..active.len());
                if rng.gen_bool(0.75) {
                    active[i].1 = hex_sha(rng);
                    active[i].2 = started;
                }
                (active[i].0.clone(), active[i].1.clone(), active[i].2)
            };
            ci_id += rng.gen_range(20..60);
            let mut attempts = Vec::new();
            let mut received = started;
            // Attempt 1 runs every suite; a retry re-runs only the suites (CI jobs) that had a
            // blocking failure, like "re-run failed jobs".
            let mut rerun: Option<Vec<&str>> = None;
            for attempt in 1..=3 {
                let mut slowness = (0.33 * normal(rng)).exp();
                if rng.gen_bool(0.1) {
                    slowness *= 1.6;
                }
                let shuffled = rng.gen_bool(0.18);
                let mut results = Vec::with_capacity(tests.len());
                let mut total_ms = 0.0;
                let mut failed_suites: Vec<&str> = Vec::new();
                for (ti, t) in tests.iter().enumerate() {
                    if rerun
                        .as_ref()
                        .is_some_and(|suites| !suites.contains(&t.suite))
                    {
                        continue;
                    }
                    let p_fail = match t.behavior {
                        Behavior::Stable => 0.000_15,
                        Behavior::AlwaysSkip => -1.0,
                        Behavior::Flaky { p, from, to } => {
                            if from <= started && started < to {
                                p
                            } else {
                                0.000_15
                            }
                        }
                        Behavior::Timing { base, k } => (base * slowness.powf(k)).min(0.6),
                        Behavior::OrderDependent => {
                            if shuffled {
                                1.0
                            } else {
                                0.0
                            }
                        }
                        Behavior::Broken { from, to } => {
                            if from <= sha_born && sha_born < to {
                                1.0
                            } else {
                                0.000_15
                            }
                        }
                        Behavior::HiddenRegression { broke_at } => {
                            if sha_born >= broke_at {
                                1.0
                            } else {
                                (0.06 * slowness.powf(2.5)).min(0.5)
                            }
                        }
                    };
                    let outcome = if p_fail < 0.0 || rng.gen_bool(0.0015) {
                        Outcome::Skip
                    } else if rng.gen::<f64>() < p_fail {
                        Outcome::Fail
                    } else {
                        Outcome::Pass
                    };
                    let timing = matches!(
                        t.behavior,
                        Behavior::Timing { .. } | Behavior::HiddenRegression { .. }
                    );
                    let mut ms = t.base_ms
                        * slowness.powf(if timing { 1.5 } else { 0.6 })
                        * rng.gen_range(0.85..1.2);
                    let message = if outcome == Outcome::Fail {
                        if timing {
                            ms = ms.max(5_000.0);
                        }
                        if !quarantined_at(&quarantines, &t.name, started)
                            && !failed_suites.contains(&t.suite)
                        {
                            failed_suites.push(t.suite);
                        }
                        Some(failure_message(t, slowness, rng))
                    } else {
                        None
                    };
                    if outcome == Outcome::Skip {
                        ms = 0.0;
                    }
                    total_ms += ms;
                    results.push((ti, outcome, ms as i32, message));
                }
                let duration_ms = 90_000 + (total_ms / 4.0) as i64;
                attempts.push(AttemptPlan {
                    received,
                    duration_ms,
                    results,
                });
                // CI retries only failures that are not quarantined, and not always.
                if failed_suites.is_empty() || attempt == 3 || !rng.gen_bool(0.7) {
                    break;
                }
                rerun = Some(failed_suites);
                received += duration_ms / 1000 + rng.gen_range(60..600);
            }
            runs.push(RunPlan {
                ci_run_id: ci_id.to_string(),
                sha,
                branch,
                started,
                attempts,
            });
        }
    }
    runs
}

/// Seed the demo project unless any project exists. Returns whether it seeded.
pub async fn seed_if_empty(pool: &PgPool, opts: &SeedOptions) -> Result<bool, SeedError> {
    let exists = sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM projects) AS "e!""#)
        .fetch_one(pool)
        .await?;
    if exists {
        return Ok(false);
    }
    let now = Utc::now()
        .duration_trunc(Duration::minutes(1))
        .unwrap_or_else(|_| Utc::now());
    seed(pool, opts, now).await?;
    Ok(true)
}

/// Write the whole dataset in one transaction and compute stats.
pub async fn seed(
    pool: &PgPool,
    opts: &SeedOptions,
    anchor: DateTime<Utc>,
) -> Result<(), SeedError> {
    let started = std::time::Instant::now();
    let mut rng = ChaCha8Rng::seed_from_u64(opts.rng_seed);
    let tests = build_tests(opts, &mut rng);
    let runs = plan_runs(opts, &tests, &mut rng);
    let at = |rel: i64| anchor + Duration::seconds(rel);

    let mut tx = pool.begin().await?;
    let conn: &mut PgConnection = &mut tx;

    // Users: the documented demo admin plus two teammates (random, unusable passwords).
    let users = [
        (
            opts.admin_email.clone(),
            "Admin".to_string(),
            hash_password(&opts.admin_password)?,
        ),
        (
            "maya@heisen.local".to_string(),
            "Maya Chen".to_string(),
            hash_password(&random_base62(24))?,
        ),
        (
            "jonas@heisen.local".to_string(),
            "Jonas Weber".to_string(),
            hash_password(&random_base62(24))?,
        ),
    ];
    let mut user_ids = Vec::new();
    for (email, name, hash) in &users {
        let id = sqlx::query_scalar!(
            r#"INSERT INTO users (email, display_name, password_hash) VALUES ($1::text::citext, $2, $3)
               ON CONFLICT (email) DO UPDATE SET display_name = excluded.display_name RETURNING id"#,
            email,
            name,
            hash
        )
        .fetch_one(&mut *conn)
        .await?;
        user_ids.push(id);
    }

    let first_run = runs.first().map(|r| r.started).unwrap_or(-opts.days * DAY);
    let last_run = runs.last().map(|r| r.started).unwrap_or(0);
    let project = sqlx::query_scalar!(
        "INSERT INTO projects (slug, name, created_at) VALUES ($1, 'acme/monorepo', $2) RETURNING id",
        DEMO_PROJECT_SLUG,
        at(first_run - DAY)
    )
    .fetch_one(&mut *conn)
    .await?;

    let token = opts
        .ingest_token
        .clone()
        .unwrap_or_else(crate::auth::new_ingest_token);
    sqlx::query!(
        r#"INSERT INTO ingest_tokens (project_id, token_hash, prefix, created_by, created_at, last_used_at)
           VALUES ($1, $2, $3, $4, $5, $6)"#,
        project,
        sha256(token.as_bytes()),
        token_prefix(&token),
        user_ids[0],
        at(first_run - DAY + 3600),
        at(last_run)
    )
    .execute(&mut *conn)
    .await?;

    // Test cases.
    let first_seen = at(first_run);
    let key_hashes: Vec<Vec<u8>> = tests
        .iter()
        .map(|t| sha256(format!("{}\0{}", t.suite, t.name).as_bytes()))
        .collect();
    let test_rows = sqlx::query!(
        r#"INSERT INTO test_cases (project_id, key_hash, suite, name, owner, first_seen_at, last_seen_at)
           SELECT $1, k, s, n, o, $6, $7
           FROM UNNEST($2::bytea[], $3::text[], $4::text[], $5::text[]) WITH ORDINALITY AS u(k, s, n, o, ord)
           ORDER BY ord
           RETURNING id"#,
        project,
        &key_hashes,
        &tests.iter().map(|t| t.suite.to_string()).collect::<Vec<_>>(),
        &tests.iter().map(|t| t.name.clone()).collect::<Vec<_>>(),
        &tests.iter().map(|t| t.owner.map(str::to_string)).collect::<Vec<_>>() as &[Option<String>],
        first_seen,
        at(last_run)
    )
    .fetch_all(&mut *conn)
    .await?;
    let test_ids: Vec<i64> = test_rows.into_iter().map(|r| r.id).collect();

    // Runs, in chronological order so ids increase with time.
    let mut run_cols = RunCols::default();
    for r in &runs {
        let latest = r.attempts.last();
        let fails = |a: &AttemptPlan| a.results.iter().filter(|x| x.1 == Outcome::Fail).count();
        let latest_fails = latest.map(fails).unwrap_or(0);
        let earlier_fails = r.attempts.iter().rev().skip(1).any(|a| fails(a) > 0);
        run_cols.ci_run_id.push(r.ci_run_id.clone());
        run_cols.sha.push(r.sha.clone());
        run_cols.branch.push(r.branch.clone());
        run_cols.started_at.push(at(r.started));
        run_cols
            .updated_at
            .push(at(latest.map(|a| a.received).unwrap_or(r.started)));
        run_cols
            .attempts
            .push(i16::try_from(r.attempts.len()).unwrap_or(1));
        run_cols.status.push(
            if latest_fails > 0 {
                "fail"
            } else if earlier_fails {
                "pass_on_retry"
            } else {
                "pass"
            }
            .to_string(),
        );
        run_cols.tests.push(
            latest
                .map(|a| i32::try_from(a.results.len()).unwrap_or(0))
                .unwrap_or(0),
        );
        run_cols
            .failures
            .push(i32::try_from(latest_fails).unwrap_or(0));
        run_cols
            .retries
            .push(i32::try_from(r.attempts.len()).unwrap_or(1) - 1);
        run_cols
            .duration_ms
            .push(r.attempts.iter().map(|a| a.duration_ms).sum());
    }
    let run_ids: Vec<i64> = sqlx::query_scalar!(
        r#"INSERT INTO runs (project_id, ci_run_id, sha, branch, started_at, updated_at, attempts, status,
                             tests, failures, retries, duration_ms)
           SELECT $1, c, s, b, st, up, a, stt, t, f, re, d
           FROM UNNEST($2::text[], $3::text[], $4::text[], $5::timestamptz[], $6::timestamptz[], $7::smallint[],
                       $8::text[], $9::int[], $10::int[], $11::int[], $12::bigint[])
                WITH ORDINALITY AS u(c, s, b, st, up, a, stt, t, f, re, d, ord)
           ORDER BY ord
           RETURNING id"#,
        project,
        &run_cols.ci_run_id,
        &run_cols.sha,
        &run_cols.branch,
        &run_cols.started_at,
        &run_cols.updated_at,
        &run_cols.attempts,
        &run_cols.status,
        &run_cols.tests,
        &run_cols.failures,
        &run_cols.retries,
        &run_cols.duration_ms,
    )
    .fetch_all(&mut *conn)
    .await?;

    // Attempts.
    let mut att = AttemptCols::default();
    for (r, &run_id) in runs.iter().zip(&run_ids) {
        for (i, a) in r.attempts.iter().enumerate() {
            att.run_id.push(run_id);
            att.attempt.push(i16::try_from(i + 1).unwrap_or(1));
            att.received_at.push(at(a.received));
            att.duration_ms.push(a.duration_ms);
            att.tests.push(i32::try_from(a.results.len()).unwrap_or(0));
            att.failures.push(
                i32::try_from(a.results.iter().filter(|x| x.1 == Outcome::Fail).count())
                    .unwrap_or(0),
            );
            att.skipped.push(
                i32::try_from(a.results.iter().filter(|x| x.1 == Outcome::Skip).count())
                    .unwrap_or(0),
            );
        }
    }
    sqlx::query!(
        r#"INSERT INTO run_attempts (run_id, attempt, received_at, duration_ms, tests, failures, skipped)
           SELECT * FROM UNNEST($1::bigint[], $2::smallint[], $3::timestamptz[], $4::bigint[], $5::int[], $6::int[], $7::int[])"#,
        &att.run_id,
        &att.attempt,
        &att.received_at,
        &att.duration_ms,
        &att.tests,
        &att.failures,
        &att.skipped,
    )
    .execute(&mut *conn)
    .await?;

    // Failure messages, grouped by normalized hash (latest sample wins).
    let mut groups: HashMap<Vec<u8>, Group> = HashMap::new();
    for r in &runs {
        for a in &r.attempts {
            for (_, _, _, msg) in &a.results {
                if let Some((message, stack)) = msg {
                    let n = engine::normalize(message);
                    let g = groups.entry(n.hash.to_vec()).or_insert_with(|| Group {
                        normalized: n.text.clone(),
                        message: String::new(),
                        stack: String::new(),
                        first: a.received,
                        last: a.received,
                    });
                    g.message.clone_from(message);
                    g.stack.clone_from(stack);
                    g.last = a.received;
                }
            }
        }
    }
    let group_list: Vec<(Vec<u8>, Group)> = groups.into_iter().collect();
    let fm_rows = sqlx::query!(
        r#"INSERT INTO failure_messages (project_id, hash, normalized, sample_message, sample_stack, first_seen_at, last_seen_at)
           SELECT $1, * FROM UNNEST($2::bytea[], $3::text[], $4::text[], $5::text[], $6::timestamptz[], $7::timestamptz[])
           RETURNING id, hash"#,
        project,
        &group_list.iter().map(|g| g.0.clone()).collect::<Vec<_>>(),
        &group_list.iter().map(|g| truncate(&g.1.normalized, 4096).to_string()).collect::<Vec<_>>(),
        &group_list.iter().map(|g| truncate(&g.1.message, 4096).to_string()).collect::<Vec<_>>(),
        &group_list.iter().map(|g| g.1.stack.clone()).collect::<Vec<_>>(),
        &group_list.iter().map(|g| at(g.1.first)).collect::<Vec<_>>(),
        &group_list.iter().map(|g| at(g.1.last)).collect::<Vec<_>>(),
    )
    .fetch_all(&mut *conn)
    .await?;
    let fm_ids: HashMap<Vec<u8>, i64> = fm_rows.into_iter().map(|r| (r.hash, r.id)).collect();

    // Results, bulk inserted in batches.
    let quarantines = planted_quarantines();
    let mut batch = ResultCols::default();
    let mut total_results = 0usize;
    for (r, &run_id) in runs.iter().zip(&run_ids) {
        for (i, a) in r.attempts.iter().enumerate() {
            for (ti, outcome, ms, msg) in &a.results {
                batch.test_id.push(test_ids[*ti]);
                batch.run_id.push(run_id);
                batch.attempt.push(i16::try_from(i + 1).unwrap_or(1));
                batch.outcome.push(outcome.code());
                batch.duration_ms.push(*ms);
                batch.message_id.push(
                    msg.as_ref().and_then(|(m, _)| {
                        fm_ids.get(engine::normalize(m).hash.as_slice()).copied()
                    }),
                );
                batch
                    .quarantined
                    .push(quarantined_at(&quarantines, &tests[*ti].name, r.started));
                if batch.test_id.len() >= RESULT_BATCH {
                    total_results += batch.flush(conn).await?;
                }
            }
        }
    }
    total_results += batch.flush(conn).await?;

    // Quarantines.
    let name_to_id: HashMap<&str, i64> = tests
        .iter()
        .zip(&test_ids)
        .map(|(t, &id)| (t.name.as_str(), id))
        .collect();
    let qs: Vec<&Quarantine> = quarantines
        .iter()
        .filter(|q| name_to_id.contains_key(q.test))
        .collect();
    sqlx::query!(
        r#"INSERT INTO quarantines (project_id, test_case_id, owner, reason, source, created_by, created_at,
                                    expires_at, released_at, released_by)
           SELECT $1, t, o, r, s, c, ca, ea, ra, CASE WHEN ra IS NULL THEN NULL ELSE c END
           FROM UNNEST($2::bigint[], $3::text[], $4::text[], $5::text[], $6::bigint[], $7::timestamptz[],
                       $8::timestamptz[], $9::timestamptz[]) AS u(t, o, r, s, c, ca, ea, ra)"#,
        project,
        &qs.iter().map(|q| name_to_id.get(q.test).copied().unwrap_or_default()).collect::<Vec<_>>(),
        &qs.iter().map(|q| q.owner.map(str::to_string)).collect::<Vec<_>>() as &[Option<String>],
        &qs.iter().map(|q| q.reason.to_string()).collect::<Vec<_>>(),
        &qs.iter().map(|q| q.source.to_string()).collect::<Vec<_>>(),
        &qs.iter().map(|q| user_ids.get(q.created_by).copied().unwrap_or(user_ids[0])).collect::<Vec<_>>(),
        &qs.iter().map(|q| at(q.created)).collect::<Vec<_>>(),
        &qs.iter().map(|q| at(q.expires)).collect::<Vec<_>>(),
        &qs.iter().map(|q| q.released.map(at)).collect::<Vec<_>>() as &[Option<DateTime<Utc>>],
    )
    .execute(&mut *conn)
    .await?;

    sqlx::query!(
        r#"INSERT INTO policies (project_id, min_flip_rate, min_evidence_pairs, window_days, expires_in_days, applied_by, applied_at)
           VALUES ($1, 0.1, 2, 30, 14, $2, $3)"#,
        project,
        user_ids[0],
        at(-8 * DAY)
    )
    .execute(&mut *conn)
    .await?;

    recompute::lock_project(conn, project).await?;
    recompute::recompute(conn, project, anchor).await?;
    tx.commit().await?;
    tracing::info!(
        tests = tests.len(),
        runs = runs.len(),
        results = total_results,
        elapsed_ms = started.elapsed().as_millis(),
        "seeded demo project {DEMO_PROJECT_SLUG}"
    );
    Ok(())
}

#[derive(Default)]
struct RunCols {
    ci_run_id: Vec<String>,
    sha: Vec<String>,
    branch: Vec<String>,
    started_at: Vec<DateTime<Utc>>,
    updated_at: Vec<DateTime<Utc>>,
    attempts: Vec<i16>,
    status: Vec<String>,
    tests: Vec<i32>,
    failures: Vec<i32>,
    retries: Vec<i32>,
    duration_ms: Vec<i64>,
}

#[derive(Default)]
struct AttemptCols {
    run_id: Vec<i64>,
    attempt: Vec<i16>,
    received_at: Vec<DateTime<Utc>>,
    duration_ms: Vec<i64>,
    tests: Vec<i32>,
    failures: Vec<i32>,
    skipped: Vec<i32>,
}

#[derive(Default)]
struct ResultCols {
    test_id: Vec<i64>,
    run_id: Vec<i64>,
    attempt: Vec<i16>,
    outcome: Vec<i16>,
    duration_ms: Vec<i32>,
    message_id: Vec<Option<i64>>,
    quarantined: Vec<bool>,
}

impl ResultCols {
    async fn flush(&mut self, conn: &mut PgConnection) -> Result<usize, sqlx::Error> {
        let n = self.test_id.len();
        if n == 0 {
            return Ok(0);
        }
        sqlx::query!(
            r#"INSERT INTO results (test_case_id, run_id, attempt, outcome, duration_ms, failure_message_id, quarantined)
               SELECT * FROM UNNEST($1::bigint[], $2::bigint[], $3::smallint[], $4::smallint[], $5::int[], $6::bigint[], $7::bool[])"#,
            &self.test_id,
            &self.run_id,
            &self.attempt,
            &self.outcome,
            &self.duration_ms,
            &self.message_id as &[Option<i64>],
            &self.quarantined,
        )
        .execute(&mut *conn)
        .await?;
        *self = Self::default();
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_is_deterministic_and_sized() {
        let opts = SeedOptions::demo("a@b.c", "0123456789", None);
        let gen = || {
            let mut rng = ChaCha8Rng::seed_from_u64(opts.rng_seed);
            let tests = build_tests(&opts, &mut rng);
            let runs = plan_runs(&opts, &tests, &mut rng);
            (tests, runs)
        };
        let (tests, runs) = gen();
        let (tests2, runs2) = gen();
        assert_eq!(tests.len(), tests2.len());
        assert_eq!(runs.len(), runs2.len());
        assert_eq!(runs[10].sha, runs2[10].sha);
        assert!((440..=470).contains(&tests.len()), "{} tests", tests.len());
        assert!((270..=330).contains(&runs.len()), "{} runs", runs.len());
        let results: usize = runs
            .iter()
            .flat_map(|r| &r.attempts)
            .map(|a| a.results.len())
            .sum();
        assert!((120_000..=150_000).contains(&results), "{results} results");
        let suites: std::collections::HashSet<&str> = tests.iter().map(|t| t.suite).collect();
        assert_eq!(suites.len(), 12);
        // Runs are chronological.
        assert!(runs.windows(2).all(|w| w[0].started <= w[1].started));
    }
}
