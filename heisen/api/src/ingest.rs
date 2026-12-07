//! Write path for one JUnit upload: one transaction, bulk UNNEST statements, recompute.

use std::collections::HashMap;
use std::time::Instant;

use chrono::{DateTime, Utc};
use engine::Outcome;
use sqlx::PgPool;

use crate::junit::{CaseOutcome, Report};
use crate::recompute;
use crate::util::sha256;

/// Validated ingest headers.
#[derive(Debug, Clone)]
pub struct RunMeta {
    pub sha: String,
    pub branch: String,
    pub ci_run_id: String,
    pub attempt: i16,
    pub duration_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngestSummary {
    pub run_id: i64,
    pub attempt: i16,
    pub tests: i32,
    pub failures: i32,
    pub skipped: i32,
    pub new_tests: i32,
    pub stats_computed_at: DateTime<Utc>,
}

fn outcome(o: CaseOutcome) -> Outcome {
    match o {
        CaseOutcome::Pass => Outcome::Pass,
        CaseOutcome::Fail => Outcome::Fail,
        CaseOutcome::Skip => Outcome::Skip,
    }
}

/// One deduplicated testcase of the upload.
struct Case {
    key: Vec<u8>,
    suite: String,
    name: String,
    outcome: Outcome,
    duration_ms: i32,
    failure: Option<(String, String)>,
}

/// Collapse duplicate testcases (parametrized collisions, shards) keeping the worse outcome.
fn dedupe(report: Report) -> Vec<Case> {
    let mut index: HashMap<Vec<u8>, usize> = HashMap::new();
    let mut cases: Vec<Case> = Vec::with_capacity(report.cases.len());
    for c in report.cases {
        let key = sha256(format!("{}\0{}", c.suite, c.name).as_bytes());
        let o = outcome(c.outcome);
        match index.get(&key) {
            Some(&i) => {
                let existing = &mut cases[i];
                if o.severity() > existing.outcome.severity() {
                    existing.outcome = o;
                    existing.failure = c.failure;
                }
                existing.duration_ms = existing.duration_ms.max(c.duration_ms);
            }
            None => {
                index.insert(key.clone(), cases.len());
                cases.push(Case {
                    key,
                    suite: c.suite,
                    name: c.name,
                    outcome: o,
                    duration_ms: c.duration_ms,
                    failure: c.failure,
                });
            }
        }
    }
    cases
}

pub async fn ingest(
    pool: &PgPool,
    project_id: i32,
    meta: &RunMeta,
    report: Report,
) -> Result<IngestSummary, sqlx::Error> {
    let started = Instant::now();
    let now = Utc::now();
    let duration_ms = meta.duration_ms.unwrap_or(report.suites_time_ms);
    let cases = dedupe(report);

    let mut tx = pool.begin().await?;
    recompute::lock_project(&mut tx, project_id).await?;

    let run_id = sqlx::query_scalar!(
        r#"INSERT INTO runs (project_id, ci_run_id, sha, branch, started_at, updated_at, attempts, status)
           VALUES ($1, $2, $3, $4, $5, $5, $6, 'pass')
           ON CONFLICT (project_id, ci_run_id) DO UPDATE SET updated_at = excluded.updated_at
           RETURNING id"#,
        project_id,
        meta.ci_run_id,
        meta.sha,
        meta.branch,
        now,
        meta.attempt
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        r#"INSERT INTO run_attempts (run_id, attempt, received_at, duration_ms, tests, failures, skipped)
           VALUES ($1, $2, $3, $4, 0, 0, 0)
           ON CONFLICT (run_id, attempt) DO UPDATE SET
             uploads = run_attempts.uploads + 1,
             duration_ms = greatest(run_attempts.duration_ms, excluded.duration_ms)"#,
        run_id,
        meta.attempt,
        now,
        duration_ms
    )
    .execute(&mut *tx)
    .await?;

    // Test cases: resolve names -> ids in one statement.
    let tc_rows = sqlx::query!(
        r#"INSERT INTO test_cases (project_id, key_hash, suite, name, first_seen_at, last_seen_at)
           SELECT $1, k, s, n, $5, $5 FROM UNNEST($2::bytea[], $3::text[], $4::text[]) AS u(k, s, n)
           ON CONFLICT (project_id, key_hash) DO UPDATE SET last_seen_at = excluded.last_seen_at
           RETURNING id, key_hash, (xmax = 0) AS "inserted!""#,
        project_id,
        &cases.iter().map(|c| c.key.clone()).collect::<Vec<_>>(),
        &cases.iter().map(|c| c.suite.clone()).collect::<Vec<_>>(),
        &cases.iter().map(|c| c.name.clone()).collect::<Vec<_>>(),
        now
    )
    .fetch_all(&mut *tx)
    .await?;
    let new_tests = tc_rows.iter().filter(|r| r.inserted).count();
    let test_ids: HashMap<Vec<u8>, i64> = tc_rows.into_iter().map(|r| (r.key_hash, r.id)).collect();

    // Failure groups by normalized message.
    let mut groups: HashMap<Vec<u8>, (String, String, String)> = HashMap::new();
    let mut case_group: Vec<Option<Vec<u8>>> = Vec::with_capacity(cases.len());
    for c in &cases {
        match (&c.failure, c.outcome) {
            (Some((message, stack)), Outcome::Fail) => {
                let n = engine::normalize(message);
                let hash = n.hash.to_vec();
                groups.insert(hash.clone(), (n.text, message.clone(), stack.clone()));
                case_group.push(Some(hash));
            }
            _ => case_group.push(None),
        }
    }
    let group_list: Vec<(Vec<u8>, (String, String, String))> = groups.into_iter().collect();
    let fm_rows = sqlx::query!(
        r#"INSERT INTO failure_messages (project_id, hash, normalized, sample_message, sample_stack, first_seen_at, last_seen_at)
           SELECT $1, h, n, m, s, $6, $6 FROM UNNEST($2::bytea[], $3::text[], $4::text[], $5::text[]) AS u(h, n, m, s)
           ON CONFLICT (project_id, hash) DO UPDATE SET
             sample_message = excluded.sample_message, sample_stack = excluded.sample_stack,
             last_seen_at = excluded.last_seen_at
           RETURNING id, hash"#,
        project_id,
        &group_list.iter().map(|g| g.0.clone()).collect::<Vec<_>>(),
        &group_list.iter().map(|g| g.1 .0.clone()).collect::<Vec<_>>(),
        &group_list.iter().map(|g| g.1 .1.clone()).collect::<Vec<_>>(),
        &group_list.iter().map(|g| g.1 .2.clone()).collect::<Vec<_>>(),
        now
    )
    .fetch_all(&mut *tx)
    .await?;
    let fm_ids: HashMap<Vec<u8>, i64> = fm_rows.into_iter().map(|r| (r.hash, r.id)).collect();

    // Snapshot of who is quarantined right now (open and unexpired).
    let quarantined: std::collections::HashSet<i64> = sqlx::query_scalar!(
        "SELECT test_case_id FROM quarantines WHERE project_id = $1 AND released_at IS NULL AND expires_at > now()",
        project_id
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .collect();

    let mut ids = Vec::with_capacity(cases.len());
    let mut outcomes = Vec::with_capacity(cases.len());
    let mut durations = Vec::with_capacity(cases.len());
    let mut messages: Vec<Option<i64>> = Vec::with_capacity(cases.len());
    let mut q_flags = Vec::with_capacity(cases.len());
    for (c, group) in cases.iter().zip(&case_group) {
        let Some(&id) = test_ids.get(&c.key) else {
            continue;
        };
        ids.push(id);
        outcomes.push(c.outcome.code());
        durations.push(c.duration_ms);
        messages.push(group.as_ref().and_then(|h| fm_ids.get(h).copied()));
        q_flags.push(quarantined.contains(&id));
    }
    // A shard re-uploading the same testcase keeps the worse outcome (fail > pass > skip).
    sqlx::query!(
        r#"INSERT INTO results (test_case_id, run_id, attempt, outcome, duration_ms, failure_message_id, quarantined)
           SELECT t, $1, $2, o, d, f, q FROM UNNEST($3::bigint[], $4::smallint[], $5::int[], $6::bigint[], $7::bool[])
                AS u(t, o, d, f, q)
           ON CONFLICT (test_case_id, run_id, attempt) DO UPDATE SET
             outcome = CASE WHEN (CASE excluded.outcome WHEN 1 THEN 2 WHEN 0 THEN 1 ELSE 0 END)
                               > (CASE results.outcome WHEN 1 THEN 2 WHEN 0 THEN 1 ELSE 0 END)
                            THEN excluded.outcome ELSE results.outcome END,
             failure_message_id = CASE WHEN excluded.outcome = 1 AND results.outcome <> 1
                                       THEN excluded.failure_message_id
                                       ELSE coalesce(results.failure_message_id, excluded.failure_message_id) END,
             duration_ms = greatest(results.duration_ms, excluded.duration_ms),
             quarantined = results.quarantined OR excluded.quarantined"#,
        run_id,
        meta.attempt,
        &ids,
        &outcomes,
        &durations,
        &messages as &[Option<i64>],
        &q_flags
    )
    .execute(&mut *tx)
    .await?;

    // Attempt counters from what is stored (covers shards), then the run summary.
    sqlx::query!(
        r#"UPDATE run_attempts a SET tests = s.tests, failures = s.failures, skipped = s.skipped
           FROM (SELECT count(*)::int AS tests,
                        (count(*) FILTER (WHERE outcome = 1))::int AS failures,
                        (count(*) FILTER (WHERE outcome = 2))::int AS skipped
                 FROM results WHERE run_id = $1 AND attempt = $2) s
           WHERE a.run_id = $1 AND a.attempt = $2"#,
        run_id,
        meta.attempt
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        r#"UPDATE runs r SET
             attempts = s.max_attempt,
             retries = s.max_attempt - 1,
             duration_ms = s.total_ms,
             started_at = least(r.started_at, s.first_at),
             tests = l.tests,
             failures = l.failures,
             status = CASE WHEN l.failures > 0 THEN 'fail'
                           WHEN s.earlier_failures > 0 THEN 'pass_on_retry'
                           ELSE 'pass' END
           FROM (SELECT max(attempt) AS max_attempt, sum(duration_ms)::bigint AS total_ms,
                        min(received_at) AS first_at,
                        count(*) FILTER (WHERE failures > 0 AND attempt < (SELECT max(attempt) FROM run_attempts WHERE run_id = $1)) AS earlier_failures
                 FROM run_attempts WHERE run_id = $1) s,
                (SELECT tests, failures FROM run_attempts WHERE run_id = $1 ORDER BY attempt DESC LIMIT 1) l
           WHERE r.id = $1"#,
        run_id
    )
    .execute(&mut *tx)
    .await?;
    let insert_ms = started.elapsed().as_millis();

    let stats_computed_at = recompute::recompute(&mut tx, project_id, now).await?;
    tx.commit().await?;

    let count = |o: Outcome| {
        i32::try_from(cases.iter().filter(|c| c.outcome == o).count()).unwrap_or(i32::MAX)
    };
    let summary = IngestSummary {
        run_id,
        attempt: meta.attempt,
        tests: i32::try_from(cases.len()).unwrap_or(i32::MAX),
        failures: count(Outcome::Fail),
        skipped: count(Outcome::Skip),
        new_tests: i32::try_from(new_tests).unwrap_or(i32::MAX),
        stats_computed_at,
    };
    tracing::info!(
        project_id,
        run_id,
        attempt = meta.attempt,
        tests = summary.tests,
        failures = summary.failures,
        insert_ms,
        ingest_ms = started.elapsed().as_millis(),
        "ingested JUnit report"
    );
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junit::TestCase;

    fn case(name: &str, outcome: CaseOutcome) -> TestCase {
        TestCase {
            suite: "s".into(),
            name: name.into(),
            outcome,
            duration_ms: 10,
            failure: None,
        }
    }

    #[test]
    fn duplicates_keep_the_worse_outcome() {
        let report = Report {
            cases: vec![
                case("a", CaseOutcome::Pass),
                case("a", CaseOutcome::Fail),
                case("a", CaseOutcome::Skip),
                case("b", CaseOutcome::Skip),
                case("b", CaseOutcome::Pass),
            ],
            suites_time_ms: 0,
        };
        let cases = dedupe(report);
        assert_eq!(cases.len(), 2);
        assert_eq!(cases[0].outcome, Outcome::Fail);
        assert_eq!(cases[1].outcome, Outcome::Pass);
    }
}
