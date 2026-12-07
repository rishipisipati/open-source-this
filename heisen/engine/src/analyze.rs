//! Whole-project analysis: per-window test stats, broken streaks and headline KPIs.

use std::collections::HashMap;

use crate::model::{History, Outcome, Run, Status, WINDOWS};
use crate::stats::{flip_rate, wilson_interval};
use crate::{DAY_SECS, MIN_BROKEN_STREAK_RUNS};

/// Stats of one test over one window ending at `now`.
#[derive(Clone, Debug, PartialEq)]
pub struct TestStats {
    pub test_id: i64,
    pub window_days: u16,
    pub status: Status,
    /// 1-based worst-first position: broken, flaky, healthy, then flip rate desc,
    /// evidence pairs desc, test id asc.
    pub rank: i32,
    /// Runs with at least one non-skipped result.
    pub runs: i32,
    pub flips: i32,
    pub flip_rate: f64,
    pub flip_ci_low: f64,
    pub flip_ci_high: f64,
    /// Distinct SHAs on which the test both passed and failed.
    pub evidence_pairs: i32,
    /// Failed attempts.
    pub failures: i32,
    /// Failed attempts inside a broken streak (the "risk" unit).
    pub broken_failures: i32,
    /// Failed attempts that were followed by a retry of the run.
    pub reruns_caused: i32,
    /// Duration of those retried attempts, split evenly among the tests that failed in them.
    pub ci_ms_lost: i64,
    pub avg_duration_ms: i32,
    pub last_flip_at: Option<i64>,
    pub last_flip_sha: Option<String>,
}

/// A run of consecutive hard-red runs: the test failed every attempt and never passed on
/// any of those SHAs.
#[derive(Clone, Debug, PartialEq)]
pub struct BrokenStreak {
    pub test_id: i64,
    pub from_run_id: i64,
    /// Last failing run; `None` while the test is still red.
    pub to_run_id: Option<i64>,
    pub first_sha: String,
    /// Failed attempts in the streak.
    pub failures: i32,
    /// Unix seconds of the first failing run.
    pub since_at: i64,
}

/// One set of headline numbers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KpiValues {
    pub flaky_tests: i32,
    pub broken_tests: i32,
    pub reruns_caused: i32,
    pub ci_ms_lost: i64,
}

/// Overview numbers for one window.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectKpis {
    pub window_days: u16,
    pub current: KpiValues,
    /// The preceding window of equal length; `None` when history is shorter than two windows.
    pub previous: Option<KpiValues>,
    /// One value per day, oldest first, `window_days` long. The last element equals `current`.
    pub series_flaky: Vec<i32>,
    pub series_broken: Vec<i32>,
    pub series_reruns: Vec<i32>,
    pub series_ci_ms_lost: Vec<i64>,
    pub runs: i32,
    pub evidence_pairs: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Analysis {
    /// One row per (test, window) for every test in `History::test_ids` and every window.
    pub stats: Vec<TestStats>,
    pub streaks: Vec<BrokenStreak>,
    pub kpis: Vec<ProjectKpis>,
}

/// Analyze a project's history as of `now` (unix seconds) for all [`WINDOWS`].
pub fn analyze(history: &History, now: i64) -> Analysis {
    let prepared = Prepared::new(history);
    let mut analysis = Analysis::default();

    for t in &prepared.tests {
        for s in &t.streaks {
            analysis.streaks.push(BrokenStreak {
                test_id: t.test_id,
                from_run_id: prepared.runs[s.first_run].id,
                to_run_id: if s.open {
                    None
                } else {
                    Some(prepared.runs[s.last_run].id)
                },
                first_sha: prepared.runs[s.first_run].sha.clone(),
                failures: s.failures,
                since_at: s.start_time,
            });
        }
    }

    let mut scratch = HashMap::new();
    for &w in &WINDOWS {
        let start = now - i64::from(w) * DAY_SECS;
        let mut rows: Vec<TestStats> = prepared
            .tests
            .iter()
            .map(|t| prepared.test_stats(t, w, start, now, &mut scratch))
            .collect();
        rows.sort_by(|a, b| {
            a.status
                .cmp(&b.status)
                .then(b.flip_rate.total_cmp(&a.flip_rate))
                .then(b.evidence_pairs.cmp(&a.evidence_pairs))
                .then(a.test_id.cmp(&b.test_id))
        });
        for (i, row) in rows.iter_mut().enumerate() {
            row.rank = i32::try_from(i + 1).unwrap_or(i32::MAX);
        }
        analysis
            .kpis
            .push(prepared.kpis(&rows, w, now, &mut scratch));
        analysis.stats.extend(rows);
    }
    analysis
}

/// One result, re-keyed by run index.
#[derive(Clone, Copy, Debug)]
struct Res {
    run: usize,
    attempt: i16,
    outcome: Outcome,
    duration_ms: i32,
}

#[derive(Clone, Debug)]
struct Streak {
    first_run: usize,
    last_run: usize,
    open: bool,
    start_time: i64,
    /// Start of the run that ended the streak (first later run with a non-skipped result).
    end_time: Option<i64>,
    failures: i32,
}

#[derive(Debug)]
struct TestHistory {
    test_id: i64,
    /// Sorted by (run, attempt).
    results: Vec<Res>,
    streaks: Vec<Streak>,
}

impl TestHistory {
    fn in_streak(&self, run: usize) -> bool {
        self.streaks
            .iter()
            .any(|s| s.first_run <= run && run <= s.last_run)
    }

    fn broken_at(&self, at: i64) -> bool {
        self.streaks
            .iter()
            .any(|s| s.start_time <= at && s.end_time.is_none_or(|end| end > at))
    }
}

struct Prepared<'a> {
    runs: Vec<&'a Run>,
    run_sha: Vec<u32>,
    run_max_attempt: Vec<i16>,
    /// `[run][attempt - 1]` = number of tests that failed in that attempt.
    attempt_failures: Vec<Vec<u32>>,
    tests: Vec<TestHistory>,
    earliest_run: Option<i64>,
}

/// Per-test, per-window accumulator.
#[derive(Default)]
struct Raw {
    runs: u32,
    flips: u32,
    transitions: u32,
    failures: u32,
    broken_failures: u32,
    reruns: u32,
    ci_ms: f64,
    duration_sum: i64,
    duration_n: i64,
    last_flip_run: Option<usize>,
    evidence: u32,
}

const SEEN_PASS: u8 = 1;
const SEEN_FAIL: u8 = 2;

impl<'a> Prepared<'a> {
    fn new(history: &'a History) -> Self {
        let mut runs: Vec<&Run> = history.runs.iter().collect();
        // Chronological order (ids break ties): windows become contiguous slices.
        runs.sort_by_key(|r| (r.started_at, r.id));
        runs.dedup_by_key(|r| r.id);
        let run_index: HashMap<i64, usize> =
            runs.iter().enumerate().map(|(i, r)| (r.id, i)).collect();

        let mut sha_ids: HashMap<&str, u32> = HashMap::new();
        let run_sha: Vec<u32> = runs
            .iter()
            .map(|r| {
                let next = u32::try_from(sha_ids.len()).unwrap_or(u32::MAX);
                *sha_ids.entry(r.sha.as_str()).or_insert(next)
            })
            .collect();

        let mut run_max_attempt: Vec<i16> = runs
            .iter()
            .map(|r| i16::try_from(r.attempt_durations_ms.len()).unwrap_or(i16::MAX))
            .collect();

        let mut by_test: HashMap<i64, Vec<Res>> = history
            .test_ids
            .iter()
            .map(|&id| (id, Vec::new()))
            .collect();
        for r in &history.results {
            let Some(&run) = run_index.get(&r.run_id) else {
                continue;
            };
            if r.attempt < 1 {
                continue;
            }
            run_max_attempt[run] = run_max_attempt[run].max(r.attempt);
            by_test.entry(r.test_id).or_default().push(Res {
                run,
                attempt: r.attempt,
                outcome: r.outcome,
                duration_ms: r.duration_ms,
            });
        }

        let mut attempt_failures: Vec<Vec<u32>> = run_max_attempt
            .iter()
            .map(|&m| vec![0; usize::try_from(m).unwrap_or(0)])
            .collect();
        let mut tests: Vec<TestHistory> = by_test
            .into_iter()
            .map(|(test_id, mut results)| {
                results.sort_by_key(|r| (r.run, r.attempt));
                for r in &results {
                    if r.outcome == Outcome::Fail {
                        if let Some(slot) = attempt_failures[r.run].get_mut(attempt_slot(r.attempt))
                        {
                            *slot += 1;
                        }
                    }
                }
                TestHistory {
                    test_id,
                    results,
                    streaks: Vec::new(),
                }
            })
            .collect();
        tests.sort_by_key(|t| t.test_id);

        let earliest_run = runs.iter().map(|r| r.started_at).min();
        let mut prepared = Prepared {
            runs,
            run_sha,
            run_max_attempt,
            attempt_failures,
            tests: Vec::new(),
            earliest_run,
        };
        for t in &mut tests {
            t.streaks = prepared.find_streaks(&t.results);
        }
        prepared.tests = tests;
        prepared
    }

    /// Consecutive runs in which the test failed every attempt and never passed on that
    /// SHA anywhere in the horizon.
    fn find_streaks(&self, results: &[Res]) -> Vec<Streak> {
        // Per-run summary of non-skipped results.
        let mut summaries: Vec<(usize, bool, bool, i32)> = Vec::new(); // run, any_pass, any_fail, fails
        let mut sha_with_pass: Vec<u32> = Vec::new();
        for r in results {
            if r.outcome == Outcome::Skip {
                continue;
            }
            let pass = r.outcome == Outcome::Pass;
            if pass {
                sha_with_pass.push(self.run_sha[r.run]);
            }
            match summaries.last_mut() {
                Some(last) if last.0 == r.run => {
                    last.1 |= pass;
                    last.2 |= !pass;
                    last.3 += i32::from(!pass);
                }
                _ => summaries.push((r.run, pass, !pass, i32::from(!pass))),
            }
        }
        sha_with_pass.sort_unstable();
        sha_with_pass.dedup();

        let hard_red = |s: &(usize, bool, bool, i32)| {
            s.2 && !s.1 && sha_with_pass.binary_search(&self.run_sha[s.0]).is_err()
        };
        let mut streaks = Vec::new();
        let mut i = 0;
        while i < summaries.len() {
            if !hard_red(&summaries[i]) {
                i += 1;
                continue;
            }
            let start = i;
            while i < summaries.len() && hard_red(&summaries[i]) {
                i += 1;
            }
            if i - start >= MIN_BROKEN_STREAK_RUNS {
                let span = &summaries[start..i];
                let first_run = span[0].0;
                let last_run = span[span.len() - 1].0;
                streaks.push(Streak {
                    first_run,
                    last_run,
                    open: i == summaries.len(),
                    start_time: self.runs[first_run].started_at,
                    end_time: summaries.get(i).map(|s| self.runs[s.0].started_at),
                    failures: span.iter().map(|s| s.3).sum(),
                });
            }
        }
        streaks
    }

    /// Results of runs started in `(start, end]`; results are sorted chronologically.
    fn window<'t>(&self, t: &'t TestHistory, start: i64, end: i64) -> &'t [Res] {
        let lo = t
            .results
            .partition_point(|r| self.runs[r.run].started_at <= start);
        let hi = t
            .results
            .partition_point(|r| self.runs[r.run].started_at <= end);
        &t.results[lo..hi.max(lo)]
    }

    fn attempt_duration(&self, run: usize, attempt: i16) -> i64 {
        self.runs[run]
            .attempt_durations_ms
            .get(attempt_slot(attempt))
            .copied()
            .unwrap_or(0)
    }

    fn raw(&self, t: &TestHistory, start: i64, end: i64, seen: &mut HashMap<u32, u8>) -> Raw {
        seen.clear();
        let mut raw = Raw::default();
        let mut prev: Option<Outcome> = None;
        let mut last_counted_run: Option<usize> = None;
        for r in self.window(t, start, end) {
            if r.outcome == Outcome::Skip {
                continue;
            }
            if last_counted_run != Some(r.run) {
                raw.runs += 1;
                last_counted_run = Some(r.run);
            }
            if let Some(p) = prev {
                raw.transitions += 1;
                if p != r.outcome {
                    raw.flips += 1;
                    raw.last_flip_run = Some(r.run);
                }
            }
            prev = Some(r.outcome);
            raw.duration_sum += i64::from(r.duration_ms);
            raw.duration_n += 1;
            let flag = if r.outcome == Outcome::Pass {
                SEEN_PASS
            } else {
                SEEN_FAIL
            };
            *seen.entry(self.run_sha[r.run]).or_default() |= flag;
            if r.outcome == Outcome::Fail {
                raw.failures += 1;
                if t.in_streak(r.run) {
                    raw.broken_failures += 1;
                }
                if r.attempt < self.run_max_attempt[r.run] {
                    raw.reruns += 1;
                    let failed_here = self.attempt_failures[r.run]
                        .get(attempt_slot(r.attempt))
                        .copied()
                        .unwrap_or(1)
                        .max(1);
                    raw.ci_ms +=
                        self.attempt_duration(r.run, r.attempt) as f64 / f64::from(failed_here);
                }
            }
        }
        raw.evidence = count_u32(
            seen.values()
                .filter(|&&v| v == SEEN_PASS | SEEN_FAIL)
                .count(),
        );
        raw
    }

    /// Cheaper check used for daily series: does the test have same-SHA evidence in the window?
    fn has_evidence(
        &self,
        t: &TestHistory,
        start: i64,
        end: i64,
        seen: &mut HashMap<u32, u8>,
    ) -> bool {
        seen.clear();
        for r in self.window(t, start, end) {
            let flag = match r.outcome {
                Outcome::Pass => SEEN_PASS,
                Outcome::Fail => SEEN_FAIL,
                Outcome::Skip => continue,
            };
            let entry = seen.entry(self.run_sha[r.run]).or_default();
            *entry |= flag;
            if *entry == SEEN_PASS | SEEN_FAIL {
                return true;
            }
        }
        false
    }

    fn status_at(
        &self,
        t: &TestHistory,
        window: u16,
        at: i64,
        seen: &mut HashMap<u32, u8>,
    ) -> Status {
        if t.broken_at(at) {
            Status::Broken
        } else if self.has_evidence(t, at - i64::from(window) * DAY_SECS, at, seen) {
            Status::Flaky
        } else {
            Status::Healthy
        }
    }

    fn test_stats(
        &self,
        t: &TestHistory,
        window: u16,
        start: i64,
        now: i64,
        seen: &mut HashMap<u32, u8>,
    ) -> TestStats {
        let raw = self.raw(t, start, now, seen);
        let status = if t.broken_at(now) {
            Status::Broken
        } else if raw.evidence > 0 {
            Status::Flaky
        } else {
            Status::Healthy
        };
        let (low, high) = wilson_interval(raw.flips, raw.transitions);
        TestStats {
            test_id: t.test_id,
            window_days: window,
            status,
            rank: 0,
            runs: to_i32(raw.runs),
            flips: to_i32(raw.flips),
            flip_rate: flip_rate(raw.flips, raw.transitions),
            flip_ci_low: low,
            flip_ci_high: high,
            evidence_pairs: to_i32(raw.evidence),
            failures: to_i32(raw.failures),
            broken_failures: to_i32(raw.broken_failures),
            reruns_caused: to_i32(raw.reruns),
            ci_ms_lost: raw.ci_ms.round() as i64,
            avg_duration_ms: if raw.duration_n == 0 {
                0
            } else {
                i32::try_from(raw.duration_sum / raw.duration_n).unwrap_or(i32::MAX)
            },
            last_flip_at: raw.last_flip_run.map(|r| self.runs[r].started_at),
            last_flip_sha: raw.last_flip_run.map(|r| self.runs[r].sha.clone()),
        }
    }

    /// Retried attempts that had at least one failing test: (run start, attempt duration).
    fn rerun_events(&self) -> Vec<(i64, i64)> {
        let mut events = Vec::new();
        for (run, fails) in self.attempt_failures.iter().enumerate() {
            let max = self.run_max_attempt[run];
            for (slot, &n) in fails.iter().enumerate() {
                let attempt = i16::try_from(slot + 1).unwrap_or(i16::MAX);
                if n > 0 && attempt < max {
                    events.push((
                        self.runs[run].started_at,
                        self.attempt_duration(run, attempt),
                    ));
                }
            }
        }
        events
    }

    fn values_at(
        &self,
        window: u16,
        at: i64,
        events: &[(i64, i64)],
        seen: &mut HashMap<u32, u8>,
    ) -> KpiValues {
        let start = at - i64::from(window) * DAY_SECS;
        let mut v = KpiValues::default();
        for t in &self.tests {
            match self.status_at(t, window, at, seen) {
                Status::Broken => v.broken_tests += 1,
                Status::Flaky => v.flaky_tests += 1,
                Status::Healthy => {}
            }
        }
        for &(_, ms) in events.iter().filter(|(ts, _)| start < *ts && *ts <= at) {
            v.reruns_caused += 1;
            v.ci_ms_lost += ms;
        }
        v
    }

    fn kpis(
        &self,
        rows: &[TestStats],
        window: u16,
        now: i64,
        seen: &mut HashMap<u32, u8>,
    ) -> ProjectKpis {
        let span = i64::from(window) * DAY_SECS;
        let start = now - span;
        let events = self.rerun_events();
        let mut current = KpiValues::default();
        for row in rows {
            match row.status {
                Status::Broken => current.broken_tests += 1,
                Status::Flaky => current.flaky_tests += 1,
                Status::Healthy => {}
            }
        }
        for &(_, ms) in events.iter().filter(|(ts, _)| start < *ts && *ts <= now) {
            current.reruns_caused += 1;
            current.ci_ms_lost += ms;
        }
        let previous = match self.earliest_run {
            Some(first) if first <= now - 2 * span => {
                Some(self.values_at(window, start, &events, seen))
            }
            _ => None,
        };

        let days = usize::from(window);
        let mut kpis = ProjectKpis {
            window_days: window,
            current,
            previous,
            series_flaky: Vec::with_capacity(days),
            series_broken: Vec::with_capacity(days),
            series_reruns: Vec::with_capacity(days),
            series_ci_ms_lost: Vec::with_capacity(days),
            runs: to_i32(count_u32(
                self.runs
                    .iter()
                    .filter(|r| start < r.started_at && r.started_at <= now)
                    .count(),
            )),
            evidence_pairs: rows.iter().map(|r| r.evidence_pairs).sum(),
        };
        for day in 0..days {
            let back = i64::try_from(days - 1 - day).unwrap_or(0);
            let day_end = now - back * DAY_SECS;
            if back == 0 {
                kpis.series_flaky.push(current.flaky_tests);
                kpis.series_broken.push(current.broken_tests);
            } else {
                let (mut flaky, mut broken) = (0, 0);
                for t in &self.tests {
                    match self.status_at(t, window, day_end, seen) {
                        Status::Broken => broken += 1,
                        Status::Flaky => flaky += 1,
                        Status::Healthy => {}
                    }
                }
                kpis.series_flaky.push(flaky);
                kpis.series_broken.push(broken);
            }
            let (mut reruns, mut ms_lost) = (0, 0);
            for &(_, ms) in events
                .iter()
                .filter(|(ts, _)| day_end - DAY_SECS < *ts && *ts <= day_end)
            {
                reruns += 1;
                ms_lost += ms;
            }
            kpis.series_reruns.push(reruns);
            kpis.series_ci_ms_lost.push(ms_lost);
        }
        kpis
    }
}

fn attempt_slot(attempt: i16) -> usize {
    usize::try_from(attempt.max(1) - 1).unwrap_or(0)
}

fn count_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn to_i32(n: u32) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::TestResult;

    const NOW: i64 = 100 * DAY_SECS;

    /// Builder for small histories: one run per call, results per test.
    #[derive(Default)]
    struct Fixture {
        history: History,
    }

    impl Fixture {
        fn run(&mut self, sha: &str, days_ago: f64, attempts: &[(i64, &[(i64, Outcome)])]) -> i64 {
            let id = i64::try_from(self.history.runs.len()).unwrap_or(0) + 1;
            self.history.runs.push(Run {
                id,
                sha: sha.to_string(),
                started_at: NOW - (days_ago * DAY_SECS as f64) as i64,
                attempt_durations_ms: attempts.iter().map(|a| a.0).collect(),
            });
            for (i, (_, results)) in attempts.iter().enumerate() {
                for &(test_id, outcome) in results.iter() {
                    if !self.history.test_ids.contains(&test_id) {
                        self.history.test_ids.push(test_id);
                    }
                    self.history.results.push(TestResult {
                        test_id,
                        run_id: id,
                        attempt: i16::try_from(i + 1).unwrap_or(1),
                        outcome,
                        duration_ms: 100,
                    });
                }
            }
            id
        }
    }

    fn stat(a: &Analysis, test: i64, window: u16) -> &TestStats {
        a.stats
            .iter()
            .find(|s| s.test_id == test && s.window_days == window)
            .unwrap_or_else(|| panic!("no stats for {test}/{window}"))
    }

    use Outcome::{Fail as F, Pass as P, Skip as S};

    #[test]
    fn same_sha_pass_and_fail_is_flaky_with_evidence() {
        let mut f = Fixture::default();
        f.run(
            "aaa1111",
            3.0,
            &[(60_000, &[(1, F), (2, P)]), (60_000, &[(1, P), (2, P)])],
        );
        f.run("bbb2222", 2.0, &[(60_000, &[(1, P), (2, P)])]);
        let a = analyze(&f.history, NOW);
        let s = stat(&a, 1, 7);
        assert_eq!(s.status, Status::Flaky);
        assert_eq!(s.evidence_pairs, 1);
        assert_eq!(s.runs, 2);
        assert_eq!(s.flips, 1); // F -> P, P -> P
        assert_eq!(s.failures, 1);
        assert_eq!(s.reruns_caused, 1);
        assert_eq!(s.ci_ms_lost, 60_000);
        assert_eq!(s.rank, 1);
        assert_eq!(stat(&a, 2, 7).status, Status::Healthy);
        assert_eq!(stat(&a, 2, 7).rank, 2);
    }

    #[test]
    fn failures_on_different_shas_without_same_sha_pass_are_not_flaky() {
        let mut f = Fixture::default();
        f.run("aaa1111", 4.0, &[(1, &[(1, F)])]);
        f.run("bbb2222", 3.0, &[(1, &[(1, P)])]);
        f.run("ccc3333", 2.0, &[(1, &[(1, F)])]);
        let a = analyze(&f.history, NOW);
        let s = stat(&a, 1, 7);
        assert_eq!(s.status, Status::Healthy);
        assert_eq!(s.flips, 2);
        assert_eq!(s.evidence_pairs, 0);
    }

    #[test]
    fn red_from_commit_x_onwards_is_broken_not_flaky() {
        let mut f = Fixture::default();
        f.run("aaa0001", 6.0, &[(1, &[(1, P)])]);
        let first = f.run("bad0002", 5.0, &[(1, &[(1, F)]), (1, &[(1, F)])]);
        f.run("bad0003", 4.0, &[(1, &[(1, F)])]);
        f.run("bad0004", 3.0, &[(1, &[(1, S)])]);
        f.run("bad0005", 2.0, &[(1, &[(1, F)])]);
        let a = analyze(&f.history, NOW);
        let s = stat(&a, 1, 7);
        assert_eq!(s.status, Status::Broken);
        assert_eq!(s.broken_failures, 4);
        assert_eq!(a.streaks.len(), 1);
        let streak = &a.streaks[0];
        assert_eq!(streak.from_run_id, first);
        assert_eq!(streak.to_run_id, None);
        assert_eq!(streak.first_sha, "bad0002");
        assert_eq!(streak.failures, 4);
        let k = a
            .kpis
            .iter()
            .find(|k| k.window_days == 7)
            .map(|k| k.current);
        assert_eq!(k.map(|k| k.broken_tests), Some(1));
    }

    #[test]
    fn fixed_break_is_healthy_but_keeps_broken_failures() {
        let mut f = Fixture::default();
        f.run("aaa0001", 9.0, &[(1, &[(1, P)])]);
        let from = f.run("bad0002", 8.0, &[(1, &[(1, F)])]);
        f.run("bad0003", 7.5, &[(1, &[(1, F)])]);
        let to = f.run("bad0004", 6.5, &[(1, &[(1, F)])]);
        f.run("fix0005", 4.0, &[(1, &[(1, P)])]);
        let a = analyze(&f.history, NOW);
        let s = stat(&a, 1, 14);
        assert_eq!(s.status, Status::Healthy);
        assert_eq!(s.broken_failures, 3);
        assert_eq!(a.streaks[0].from_run_id, from);
        assert_eq!(a.streaks[0].to_run_id, Some(to));
        // The 14-day broken series shows the streak while it lasted.
        let k = a.kpis.iter().find(|k| k.window_days == 14).cloned();
        let series = k.map(|k| k.series_broken).unwrap_or_default();
        assert_eq!(series.len(), 14);
        assert_eq!(series[13], 0);
        assert_eq!(series[13 - 5], 1); // 5 days ago: still red
    }

    #[test]
    fn two_red_runs_are_not_a_streak() {
        let mut f = Fixture::default();
        f.run("aaa0001", 3.0, &[(1, &[(1, P)])]);
        f.run("bbb0002", 2.0, &[(1, &[(1, F)])]);
        f.run("ccc0003", 1.0, &[(1, &[(1, F)])]);
        let a = analyze(&f.history, NOW);
        assert!(a.streaks.is_empty());
        assert_eq!(stat(&a, 1, 7).status, Status::Healthy);
    }

    #[test]
    fn a_pass_on_the_same_sha_breaks_a_red_streak() {
        let mut f = Fixture::default();
        f.run("aaa0001", 4.0, &[(1, &[(1, F)])]);
        f.run("bbb0002", 3.0, &[(1, &[(1, F)])]);
        f.run("ccc0003", 2.0, &[(1, &[(1, F)])]);
        f.run("bbb0002", 1.0, &[(1, &[(1, P)])]); // re-run of bbb passes -> flaky evidence
        let a = analyze(&f.history, NOW);
        assert!(a.streaks.is_empty());
        assert_eq!(stat(&a, 1, 7).status, Status::Flaky);
    }

    #[test]
    fn windows_limit_what_counts() {
        let mut f = Fixture::default();
        f.run("aaa0001", 20.0, &[(1, &[(1, F)]), (1, &[(1, P)])]);
        f.run("bbb0002", 1.0, &[(1, &[(1, P)])]);
        let a = analyze(&f.history, NOW);
        assert_eq!(stat(&a, 1, 7).status, Status::Healthy);
        assert_eq!(stat(&a, 1, 7).runs, 1);
        assert_eq!(stat(&a, 1, 30).status, Status::Flaky);
        assert_eq!(stat(&a, 1, 30).runs, 2);
    }

    #[test]
    fn ci_time_is_split_among_tests_failing_in_the_same_attempt() {
        let mut f = Fixture::default();
        f.run(
            "aaa0001",
            1.0,
            &[
                (90_000, &[(1, F), (2, F), (3, F)]),
                (90_000, &[(1, P), (2, P), (3, P)]),
            ],
        );
        let a = analyze(&f.history, NOW);
        for t in 1..=3 {
            assert_eq!(stat(&a, t, 7).ci_ms_lost, 30_000);
        }
        let k = a
            .kpis
            .iter()
            .find(|k| k.window_days == 7)
            .map(|k| k.current);
        assert_eq!(
            k.map(|k| (k.reruns_caused, k.ci_ms_lost)),
            Some((1, 90_000))
        );
    }

    #[test]
    fn unretried_failures_cost_nothing() {
        let mut f = Fixture::default();
        f.run("aaa0001", 1.0, &[(90_000, &[(1, F)])]);
        let a = analyze(&f.history, NOW);
        assert_eq!(stat(&a, 1, 7).reruns_caused, 0);
        assert_eq!(stat(&a, 1, 7).ci_ms_lost, 0);
    }

    #[test]
    fn ranks_broken_then_flip_rate() {
        let mut f = Fixture::default();
        // test 1: flaky with low flip rate, test 2: flaky with high flip rate, test 3: broken
        f.run(
            "aaa0001",
            6.0,
            &[
                (1, &[(1, F), (2, F), (3, P)]),
                (1, &[(1, P), (2, P), (3, P)]),
            ],
        );
        f.run(
            "bbb0002",
            5.0,
            &[
                (1, &[(1, P), (2, F), (3, F)]),
                (1, &[(1, P), (2, P), (3, F)]),
            ],
        );
        f.run("ccc0003", 4.0, &[(1, &[(1, P), (2, P), (3, F)])]);
        f.run("ddd0004", 3.0, &[(1, &[(1, P), (2, P), (3, F)])]);
        let a = analyze(&f.history, NOW);
        assert_eq!(stat(&a, 3, 7).rank, 1);
        assert_eq!(stat(&a, 2, 7).rank, 2);
        assert_eq!(stat(&a, 1, 7).rank, 3);
    }

    #[test]
    fn previous_window_needs_enough_history() {
        let mut f = Fixture::default();
        f.run("aaa0001", 20.0, &[(1, &[(1, F)]), (1, &[(1, P)])]);
        f.run("bbb0002", 1.0, &[(1, &[(1, P)])]);
        let a = analyze(&f.history, NOW);
        let prev = |w: u16| {
            a.kpis
                .iter()
                .find(|k| k.window_days == w)
                .and_then(|k| k.previous)
        };
        assert_eq!(prev(7).map(|p| p.flaky_tests), Some(0));
        assert_eq!(prev(7).map(|p| p.reruns_caused), Some(0));
        assert_eq!(prev(14).map(|p| p.flaky_tests), None); // 2 x 14 = 28 days > 20
        let k30 = a.kpis.iter().find(|k| k.window_days == 30).cloned();
        assert_eq!(k30.as_ref().map(|k| k.series_flaky.len()), Some(30));
        assert_eq!(k30.as_ref().map(|k| k.current.flaky_tests), Some(1));
        assert_eq!(k30.as_ref().map(|k| k.runs), Some(2));
    }

    #[test]
    fn every_known_test_gets_a_row_per_window() {
        let mut f = Fixture::default();
        f.history.test_ids.push(42);
        f.run("aaa0001", 1.0, &[(1, &[(1, P)])]);
        let a = analyze(&f.history, NOW);
        assert_eq!(a.stats.len(), 2 * WINDOWS.len());
        let s = stat(&a, 42, 30);
        assert_eq!((s.runs, s.flip_ci_low, s.flip_ci_high), (0, 0.0, 1.0));
    }
}
