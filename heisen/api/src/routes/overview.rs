//! Overview KPIs and the flake matrix.

use std::collections::HashMap;

use axum::extract::{RawQuery, State};
use axum::Json;
use chrono::{DateTime, Utc};
use engine::{CellAttempt, Outcome};
use serde::Serialize;

use super::project_id;
use crate::error::ApiResult;
use crate::extract::{bounded, query_pairs, ApiPath, ApiQuery, Window, WindowQuery};
use crate::state::AppState;

#[derive(Serialize)]
pub struct Kpi {
    value: i64,
    previous: Option<i64>,
    series: Vec<i64>,
}

#[derive(Serialize)]
pub struct Kpis {
    flaky_tests: Kpi,
    broken_tests: Kpi,
    reruns_caused: Kpi,
    ci_ms_lost: Kpi,
}

#[derive(Serialize)]
pub struct Overview {
    window_days: u16,
    computed_at: Option<DateTime<Utc>>,
    runs: i32,
    evidence_pairs: i32,
    kpis: Kpis,
}

fn kpi(
    value: impl Into<i64>,
    previous: Option<impl Into<i64>>,
    series: Vec<impl Into<i64>>,
) -> Kpi {
    Kpi {
        value: value.into(),
        previous: previous.map(Into::into),
        series: series.into_iter().map(Into::into).collect(),
    }
}

/// `GET /api/v1/projects/{p}/overview`: one precomputed row.
pub async fn overview(
    State(state): State<AppState>,
    ApiPath(slug): ApiPath<String>,
    ApiQuery(q): ApiQuery<WindowQuery>,
) -> ApiResult<Json<Overview>> {
    let window = q.window()?;
    let project = project_id(&state.pool, &slug).await?;
    let computed_at = sqlx::query_scalar!(
        "SELECT stats_computed_at FROM projects WHERE id = $1",
        project
    )
    .fetch_one(&state.pool)
    .await?;
    let row = sqlx::query!(
        "SELECT * FROM project_kpis WHERE project_id = $1 AND window_days = $2",
        project,
        window.days()
    )
    .fetch_optional(&state.pool)
    .await?;
    let days = usize::from(window.0);
    let overview = match row {
        Some(k) => Overview {
            window_days: window.0,
            computed_at,
            runs: k.runs,
            evidence_pairs: k.evidence_pairs,
            kpis: Kpis {
                flaky_tests: kpi(k.flaky_tests, k.prev_flaky_tests, k.series_flaky),
                broken_tests: kpi(k.broken_tests, k.prev_broken_tests, k.series_broken),
                reruns_caused: kpi(k.reruns_caused, k.prev_reruns_caused, k.series_reruns),
                ci_ms_lost: kpi(k.ci_ms_lost, k.prev_ci_ms_lost, k.series_ci_ms_lost),
            },
        },
        // Nothing ingested yet: the empty state.
        None => Overview {
            window_days: window.0,
            computed_at: None,
            runs: 0,
            evidence_pairs: 0,
            kpis: Kpis {
                flaky_tests: kpi(0, None::<i64>, vec![0; days]),
                broken_tests: kpi(0, None::<i64>, vec![0; days]),
                reruns_caused: kpi(0, None::<i64>, vec![0; days]),
                ci_ms_lost: kpi(0, None::<i64>, vec![0; days]),
            },
        },
    };
    Ok(Json(overview))
}

#[derive(Serialize)]
pub struct RunRef {
    id: i64,
    sha: String,
    branch: String,
    started_at: DateTime<Utc>,
    status: String,
}

#[derive(Serialize)]
pub struct MatrixRow {
    test_id: i64,
    suite: String,
    name: String,
    status: String,
    quarantined: bool,
    flip_rate: f64,
    cells: Vec<String>,
}

#[derive(Serialize)]
pub struct Matrix {
    window_days: u16,
    total_tests: i64,
    runs: Vec<RunRef>,
    rows: Vec<MatrixRow>,
}

/// A failure inside a broken streak renders as `x`.
#[derive(Default)]
pub struct StreakIndex(HashMap<i64, Vec<(i64, Option<i64>)>>);

impl StreakIndex {
    pub fn insert(&mut self, test_id: i64, from: i64, to: Option<i64>) {
        self.0.entry(test_id).or_default().push((from, to));
    }

    pub fn is_broken(&self, test_id: i64, run_id: i64) -> bool {
        self.0.get(&test_id).is_some_and(|spans| {
            spans
                .iter()
                .any(|&(from, to)| from <= run_id && to.is_none_or(|t| run_id <= t))
        })
    }
}

/// Accumulates one cell from attempts ordered by attempt number.
#[derive(Default)]
pub struct CellBuilder {
    attempts: Vec<CellAttempt>,
    quarantined: bool,
}

impl CellBuilder {
    pub fn push(&mut self, outcome: Outcome, broken: bool, quarantined: bool) {
        self.attempts.push(CellAttempt {
            outcome,
            broken: broken && outcome == Outcome::Fail,
        });
        self.quarantined |= quarantined;
    }

    pub fn finish(&self) -> String {
        engine::cell(&self.attempts, self.quarantined)
    }
}

/// `GET /api/v1/projects/{p}/matrix`
pub async fn matrix(
    State(state): State<AppState>,
    ApiPath(slug): ApiPath<String>,
    RawQuery(raw): RawQuery,
) -> ApiResult<Json<Matrix>> {
    let params = query_pairs(raw.as_deref());
    let get = |k: &str| {
        params
            .iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.as_str())
    };
    let window = Window::parse(get("window"))?;
    let run_count = bounded("runs", get("runs"), 40, 10, 60)?;
    let limit = bounded("limit", get("limit"), 500, 1, 2000)?;
    let branch = get("branch").filter(|b| !b.is_empty()).map(str::to_string);
    if branch.as_ref().is_some_and(|b| b.len() > 255) {
        return Err(crate::error::ApiError::bad_request(
            "branch must be at most 255 characters.",
        ));
    }
    let project = project_id(&state.pool, &slug).await?;

    let mut runs = sqlx::query_as!(
        RunRef,
        r#"SELECT id, sha, branch, started_at, status FROM runs
           WHERE project_id = $1 AND ($2::text IS NULL OR branch = $2)
           ORDER BY started_at DESC, id DESC LIMIT $3"#,
        project,
        branch,
        run_count
    )
    .fetch_all(&state.pool)
    .await?;
    runs.reverse();

    let tests = sqlx::query!(
        r#"SELECT ts.test_case_id, tc.suite, tc.name, ts.status, ts.flip_rate,
                  EXISTS (SELECT 1 FROM quarantines q WHERE q.test_case_id = ts.test_case_id
                          AND q.released_at IS NULL AND q.expires_at > now()) AS "quarantined!",
                  count(*) OVER () AS "total!"
           FROM test_stats ts JOIN test_cases tc ON tc.id = ts.test_case_id
           WHERE ts.project_id = $1 AND ts.window_days = $2
           ORDER BY ts.rank LIMIT $3"#,
        project,
        window.days(),
        limit
    )
    .fetch_all(&state.pool)
    .await?;
    let total_tests = match tests.first() {
        Some(t) => t.total,
        None => 0,
    };

    let run_ids: Vec<i64> = runs.iter().map(|r| r.id).collect();
    let test_ids: Vec<i64> = tests.iter().map(|t| t.test_case_id).collect();
    let mut streaks = StreakIndex::default();
    for s in sqlx::query!(
        "SELECT test_case_id, from_run_id, to_run_id FROM broken_streaks WHERE project_id = $1 AND test_case_id = ANY($2)",
        project,
        &test_ids
    )
    .fetch_all(&state.pool)
    .await?
    {
        streaks.insert(s.test_case_id, s.from_run_id, s.to_run_id);
    }

    let column: HashMap<i64, usize> = run_ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
    let mut cells: HashMap<i64, Vec<CellBuilder>> = HashMap::new();
    // Pass the run ids as an array (not a subquery) so the planner uses results_run_idx.
    let results = sqlx::query!(
        r#"SELECT test_case_id, run_id, attempt, outcome, quarantined FROM results
           WHERE run_id = ANY($1) AND test_case_id = ANY($2)
           ORDER BY test_case_id, run_id, attempt"#,
        &run_ids,
        &test_ids
    )
    .fetch_all(&state.pool)
    .await?;
    for r in results {
        let Some(&col) = column.get(&r.run_id) else {
            continue;
        };
        let row = cells
            .entry(r.test_case_id)
            .or_insert_with(|| run_ids.iter().map(|_| CellBuilder::default()).collect());
        let outcome = Outcome::from_code(r.outcome);
        row[col].push(
            outcome,
            streaks.is_broken(r.test_case_id, r.run_id),
            r.quarantined,
        );
    }

    let rows = tests
        .into_iter()
        .map(|t| MatrixRow {
            cells: match cells.get(&t.test_case_id) {
                Some(row) => row.iter().map(CellBuilder::finish).collect(),
                None => vec![String::new(); run_ids.len()],
            },
            test_id: t.test_case_id,
            suite: t.suite,
            name: t.name,
            status: t.status,
            quarantined: t.quarantined,
            flip_rate: t.flip_rate,
        })
        .collect();
    Ok(Json(Matrix {
        window_days: window.0,
        total_tests,
        runs,
        rows,
    }))
}
