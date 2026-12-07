//! Rebuild the derived tables (test_stats, broken_streaks, project_kpis) for one project.
//!
//! Called inside the ingest transaction (under `pg_advisory_xact_lock(project_id)`), by the
//! seed, and by `heisen recompute --project <slug>`. Always the same code path.

use std::time::Instant;

use chrono::{DateTime, Duration, Utc};
use engine::{History, Outcome, Run, TestResult};
use sqlx::PgConnection;

use crate::util::from_unix;

/// Results older than this are not loaded: 90-day max window + the previous window.
pub const HORIZON_DAYS: i64 = 180;

pub async fn lock_project(conn: &mut PgConnection, project_id: i32) -> Result<(), sqlx::Error> {
    sqlx::query!(
        "SELECT pg_advisory_xact_lock($1::bigint)",
        i64::from(project_id)
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Load the horizon, run the engine and rewrite the derived tables. Returns `stats_computed_at`.
pub async fn recompute(
    conn: &mut PgConnection,
    project_id: i32,
    now: DateTime<Utc>,
) -> Result<DateTime<Utc>, sqlx::Error> {
    let started = Instant::now();
    let since = now - Duration::days(HORIZON_DAYS);
    let history = load_history(conn, project_id, since).await?;
    let loaded_ms = started.elapsed().as_millis();
    let analysis = engine::analyze(&history, now.timestamp());
    let analyzed_ms = started.elapsed().as_millis();
    write_stats(conn, project_id, &analysis).await?;
    sqlx::query!(
        "UPDATE projects SET stats_computed_at = $2 WHERE id = $1",
        project_id,
        now
    )
    .execute(&mut *conn)
    .await?;
    tracing::info!(
        project_id,
        results = history.results.len(),
        tests = history.test_ids.len(),
        load_ms = loaded_ms,
        analyze_ms = analyzed_ms - loaded_ms,
        recompute_ms = started.elapsed().as_millis(),
        "stats recomputed"
    );
    Ok(now)
}

async fn load_history(
    conn: &mut PgConnection,
    project_id: i32,
    since: DateTime<Utc>,
) -> Result<History, sqlx::Error> {
    let test_ids = sqlx::query_scalar!(
        "SELECT id FROM test_cases WHERE project_id = $1",
        project_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let run_rows = sqlx::query!(
        r#"SELECT r.id, r.sha, r.started_at,
                  array_agg(a.attempt ORDER BY a.attempt) AS "attempts!",
                  array_agg(a.duration_ms ORDER BY a.attempt) AS "durations!"
           FROM runs r JOIN run_attempts a ON a.run_id = r.id
           WHERE r.project_id = $1 AND r.started_at > $2
           GROUP BY r.id"#,
        project_id,
        since
    )
    .fetch_all(&mut *conn)
    .await?;
    let runs = run_rows
        .into_iter()
        .map(|r| {
            let max = r.attempts.iter().copied().max().unwrap_or(1);
            let mut durations = vec![0; usize::try_from(max).unwrap_or(1)];
            for (attempt, ms) in r.attempts.iter().zip(&r.durations) {
                if let Some(slot) = usize::try_from(*attempt - 1)
                    .ok()
                    .and_then(|i| durations.get_mut(i))
                {
                    *slot = *ms;
                }
            }
            Run {
                id: r.id,
                sha: r.sha,
                started_at: r.started_at.timestamp(),
                attempt_durations_ms: durations,
            }
        })
        .collect();
    let results = sqlx::query!(
        r#"SELECT res.test_case_id, res.run_id, res.attempt, res.outcome, res.duration_ms
           FROM results res JOIN runs r ON r.id = res.run_id
           WHERE r.project_id = $1 AND r.started_at > $2"#,
        project_id,
        since
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| TestResult {
        test_id: r.test_case_id,
        run_id: r.run_id,
        attempt: r.attempt,
        outcome: Outcome::from_code(r.outcome),
        duration_ms: r.duration_ms,
    })
    .collect();
    Ok(History {
        runs,
        results,
        test_ids,
    })
}

async fn write_stats(
    conn: &mut PgConnection,
    project_id: i32,
    a: &engine::Analysis,
) -> Result<(), sqlx::Error> {
    sqlx::query!("DELETE FROM test_stats WHERE project_id = $1", project_id)
        .execute(&mut *conn)
        .await?;
    let s = &a.stats;
    let col = |f: fn(&engine::TestStats) -> i32| s.iter().map(f).collect::<Vec<i32>>();
    sqlx::query!(
        r#"INSERT INTO test_stats (project_id, window_days, test_case_id, status, rank, runs, flips,
               flip_rate, flip_ci_low, flip_ci_high, evidence_pairs, failures, broken_failures,
               reruns_caused, ci_ms_lost, avg_duration_ms, last_flip_at, last_flip_sha)
           SELECT $1, * FROM UNNEST($2::smallint[], $3::bigint[], $4::text[], $5::int[], $6::int[],
               $7::int[], $8::float8[], $9::float8[], $10::float8[], $11::int[], $12::int[], $13::int[],
               $14::int[], $15::bigint[], $16::int[], $17::timestamptz[], $18::text[])"#,
        project_id,
        &s.iter().map(|r| i16::try_from(r.window_days).unwrap_or(30)).collect::<Vec<_>>(),
        &s.iter().map(|r| r.test_id).collect::<Vec<_>>(),
        &s.iter().map(|r| r.status.as_str().to_string()).collect::<Vec<_>>(),
        &col(|r| r.rank),
        &col(|r| r.runs),
        &col(|r| r.flips),
        &s.iter().map(|r| r.flip_rate).collect::<Vec<_>>(),
        &s.iter().map(|r| r.flip_ci_low).collect::<Vec<_>>(),
        &s.iter().map(|r| r.flip_ci_high).collect::<Vec<_>>(),
        &col(|r| r.evidence_pairs),
        &col(|r| r.failures),
        &col(|r| r.broken_failures),
        &col(|r| r.reruns_caused),
        &s.iter().map(|r| r.ci_ms_lost).collect::<Vec<_>>(),
        &col(|r| r.avg_duration_ms),
        &s.iter().map(|r| r.last_flip_at.map(from_unix)).collect::<Vec<_>>() as &[Option<DateTime<Utc>>],
        &s.iter().map(|r| r.last_flip_sha.clone()).collect::<Vec<_>>() as &[Option<String>],
    )
    .execute(&mut *conn)
    .await?;

    sqlx::query!(
        "DELETE FROM broken_streaks WHERE project_id = $1",
        project_id
    )
    .execute(&mut *conn)
    .await?;
    let b = &a.streaks;
    sqlx::query!(
        r#"INSERT INTO broken_streaks (project_id, test_case_id, from_run_id, to_run_id, first_sha, failures)
           SELECT $1, * FROM UNNEST($2::bigint[], $3::bigint[], $4::bigint[], $5::text[], $6::int[])"#,
        project_id,
        &b.iter().map(|r| r.test_id).collect::<Vec<_>>(),
        &b.iter().map(|r| r.from_run_id).collect::<Vec<_>>(),
        &b.iter().map(|r| r.to_run_id).collect::<Vec<_>>() as &[Option<i64>],
        &b.iter().map(|r| r.first_sha.clone()).collect::<Vec<_>>(),
        &b.iter().map(|r| r.failures).collect::<Vec<_>>(),
    )
    .execute(&mut *conn)
    .await?;

    sqlx::query!("DELETE FROM project_kpis WHERE project_id = $1", project_id)
        .execute(&mut *conn)
        .await?;
    // One row per window (4 rows); the series arrays have different lengths per window.
    for k in &a.kpis {
        let prev = k.previous;
        sqlx::query!(
            r#"INSERT INTO project_kpis (project_id, window_days, flaky_tests, broken_tests, reruns_caused,
                   ci_ms_lost, prev_flaky_tests, prev_broken_tests, prev_reruns_caused, prev_ci_ms_lost,
                   series_flaky, series_broken, series_reruns, series_ci_ms_lost, runs, evidence_pairs)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)"#,
            project_id,
            i16::try_from(k.window_days).unwrap_or(30),
            k.current.flaky_tests,
            k.current.broken_tests,
            k.current.reruns_caused,
            k.current.ci_ms_lost,
            prev.map(|p| p.flaky_tests),
            prev.map(|p| p.broken_tests),
            prev.map(|p| p.reruns_caused),
            prev.map(|p| p.ci_ms_lost),
            &k.series_flaky,
            &k.series_broken,
            &k.series_reruns,
            &k.series_ci_ms_lost,
            k.runs,
            k.evidence_pairs,
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}
