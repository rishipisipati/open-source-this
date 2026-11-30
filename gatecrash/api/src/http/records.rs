//! v2 records + garage: Speedrun courses (records, run history), PB ghost, trophy room, garage streak
//! and nudge. Everything is derived from finished Speedrun rides (`rides_records_idx`), the PB ride's
//! presentations, `item_fluency` and `player_streaks`; the course math is in `domain::speedrun`.

use axum::extract::{Path, State};
use axum::Json;
use std::collections::{BTreeMap, HashMap};

use super::auth::CurrentUser;
use super::{path_id, AppState, Params};
use crate::domain::fluency;
use crate::domain::speedrun::{self, Medal, DEFAULT_SEED, MAX_SEED};
use crate::domain::streak;
use crate::error::{AppError, AppResult, FieldErrors};
use crate::model::{
    Course, CourseList, CourseRecord, CourseRef, FluencyCounts, Garage, Ghost, GhostGate, GhostPb, MedalTarget,
    MedalTimes, Nudge, RunPoint, Split, StreakView, TitleCount, Trophies, TrophyBank,
};
use crate::store::banks as bank_store;
use crate::store::records::{self as store, RunRow};
use crate::store::rides::{self as ride_store, ItemText};

/// Most recent finished runs listed per course.
pub const RUNS_LISTED: usize = 50;
/// Nudge when the PB is within this fraction of the next medal's time.
const NUDGE_GAP: f64 = 0.15;

// ------------------------------------------------------------------ shared course math

/// Course of a bank for a seed: item ids in course order + its CourseRef. `items` = the bank's items in
/// seq order.
pub fn course_of(items: &[&ItemText], seed: i32) -> (Vec<i64>, CourseRef) {
    let ids: Vec<i64> = items.iter().map(|i| i.id).collect();
    let course = speedrun::course(&ids, seed);
    let words: HashMap<i64, usize> = items.iter().map(|i| (i.id, speedrun::words(&i.stem, &i.options))).collect();
    let par = speedrun::par_ms(course.iter().map(|id| words.get(id).copied().unwrap_or(0)));
    let size = course.len() as i32;
    (course, CourseRef { seed, size, par_ms: par, is_default: seed == DEFAULT_SEED })
}

pub fn medal_str(m: Option<Medal>) -> Option<&'static str> {
    m.map(Medal::as_str)
}

pub fn medal_target(pb_ms: i32, par: i32) -> Option<MedalTarget> {
    speedrun::next_medal(pb_ms, par).map(|(m, target_ms, gap_ms)| MedalTarget { medal: Some(m.as_str()), target_ms, gap_ms })
}

/// Fastest run (ties: the earlier one).
pub fn pb_of<'a>(runs: impl IntoIterator<Item = &'a RunRow>) -> Option<&'a RunRow> {
    runs.into_iter().min_by_key(|r| (r.official_ms, r.ended_at, r.id))
}

/// Splits of a run (`cum` = cumulative split_ms) against the PB of `earlier` runs and their best
/// durations per index.
pub fn splits_against(n: i32, cum: &[i32], earlier: &[&RunRow]) -> Vec<Split> {
    let pb = pb_of(earlier.iter().copied()).map(|r| r.split_ms.as_slice());
    let prior_best = speedrun::best_splits(earlier.iter().map(|r| r.split_ms.as_slice()));
    (0..cum.len())
        .filter_map(|i| speedrun::split_info(n, cum, i, pb, &prior_best))
        .map(|s| Split {
            index: s.index,
            cleared: s.cleared,
            elapsed_ms: s.elapsed_ms,
            split_ms: s.split_ms,
            pb_delta_ms: s.pb_delta_ms,
            best: s.best,
        })
        .collect()
}

fn medal_times_dto(par: i32) -> MedalTimes {
    let t = speedrun::medal_times(par);
    MedalTimes {
        diamond: i64::from(t.diamond),
        gold: i64::from(t.gold),
        silver: i64::from(t.silver),
        bronze: i64::from(t.bronze),
    }
}

/// Course card: thresholds, record, next medal and the last 50 runs (`runs` oldest first, this course).
pub fn course_dto(cref: CourseRef, runs: &[&RunRow]) -> Course {
    let par = cref.par_ms;
    let record = pb_of(runs.iter().copied()).map(|pb| CourseRecord {
        attempts: runs.len() as i64,
        pb_ms: pb.official_ms,
        pb_ride_id: pb.id,
        pb_at: pb.ended_at,
        medal: medal_str(speedrun::medal(pb.official_ms, par)),
        sum_of_best_ms: speedrun::sum_of_best(runs.iter().map(|r| r.split_ms.as_slice())).unwrap_or(pb.official_ms),
        best_split_ms: speedrun::best_splits(runs.iter().map(|r| r.split_ms.as_slice())),
    });
    let next_medal = record.as_ref().and_then(|r| medal_target(r.pb_ms, par));
    let skip = runs.len().saturating_sub(RUNS_LISTED);
    let points = runs
        .iter()
        .enumerate()
        .skip(skip)
        .map(|(i, r)| RunPoint {
            ride_id: r.id,
            attempt: i as i64 + 1,
            official_ms: r.official_ms,
            medal: medal_str(speedrun::medal(r.official_ms, par)),
            ended_at: r.ended_at,
        })
        .collect();
    Course { course: cref, medal_ms: medal_times_dto(par), record, next_medal, runs: points }
}

/// Courses of one bank: default first, then seeds with a finished run by last run desc.
/// `items` = the bank's items (seq order), `runs` = the bank's finished runs (oldest first).
pub fn bank_courses(items: &[&ItemText], runs: &[&RunRow]) -> Vec<Course> {
    let mut by_seed: BTreeMap<i32, Vec<&RunRow>> = BTreeMap::new();
    for r in runs {
        by_seed.entry(r.course_seed).or_default().push(r);
    }
    let mut seeds: Vec<(i32, chrono::DateTime<chrono::Utc>)> = by_seed
        .iter()
        .filter(|(s, _)| **s != DEFAULT_SEED)
        .filter_map(|(s, v)| v.last().map(|r| (*s, r.ended_at)))
        .collect();
    seeds.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    std::iter::once(DEFAULT_SEED)
        .chain(seeds.into_iter().map(|(s, _)| s))
        .map(|seed| {
            let (_, cref) = course_of(items, seed);
            course_dto(cref, by_seed.get(&seed).map(Vec::as_slice).unwrap_or(&[]))
        })
        .collect()
}

pub fn fluency_dto(item_count: i64, c: Option<&[i64; 3]>) -> FluencyCounts {
    let [l, f, k] = c.copied().unwrap_or([0, 0, 0]);
    let [new, learned, fluent, locked] = fluency::counts(item_count, l, f, k);
    FluencyCounts { new, learned, fluent, locked }
}

/// Validate a client tz: IANA-looking name (<= 64 chars) known to Postgres' tz database.
pub async fn check_tz(st: &AppState, fe: &mut FieldErrors, tz: Option<&str>) -> AppResult<()> {
    let Some(tz) = tz else { return Ok(()) };
    let shape = !tz.is_empty()
        && tz.len() <= 64
        && tz.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+'));
    if !shape || !store::tz_exists(&st.pool, tz).await? {
        fe.add("tz", "Unknown time zone; send an IANA name such as Europe/Berlin.");
    }
    Ok(())
}

struct BankInfo {
    id: i64,
    name: String,
    item_count: i64,
    courses: Vec<Course>,
}

/// Every bank of the user (by name) with its courses.
async fn all_courses(st: &AppState, user_id: i64) -> AppResult<(Vec<BankInfo>, Vec<RunRow>)> {
    let banks = bank_store::rows(&st.pool, user_id, None).await?;
    let ids: Vec<i64> = banks.iter().map(|b| b.id).collect();
    let items = ride_store::item_texts(&st.pool, &ids).await?;
    let runs = store::finished_runs(&st.pool, user_id, None, None).await?;
    let out = banks
        .into_iter()
        .map(|b| {
            let its: Vec<&ItemText> = items.iter().filter(|i| i.bank_id == b.id).collect();
            let rs: Vec<&RunRow> = runs.iter().filter(|r| r.bank_id == b.id).collect();
            BankInfo { id: b.id, name: b.name, item_count: b.item_count, courses: bank_courses(&its, &rs) }
        })
        .collect();
    Ok((out, runs))
}

// ------------------------------------------------------------------ handlers

/// GET /api/banks/{bank_id}/courses
pub async fn courses(State(st): State<AppState>, me: CurrentUser, Path(raw): Path<String>) -> AppResult<Json<CourseList>> {
    let id = path_id(&raw, "Bank")?;
    if bank_store::owned_name(&st.pool, me.user.id, id).await?.is_none() {
        return Err(AppError::NotFound(format!("Bank {id} does not exist.")));
    }
    let items = ride_store::item_texts(&st.pool, &[id]).await?;
    let runs = store::finished_runs(&st.pool, me.user.id, Some(id), None).await?;
    let its: Vec<&ItemText> = items.iter().collect();
    let rs: Vec<&RunRow> = runs.iter().collect();
    Ok(Json(CourseList { bank_id: id, items: bank_courses(&its, &rs) }))
}

/// GET /api/banks/{bank_id}/courses/{seed}/ghost
pub async fn ghost(
    State(st): State<AppState>,
    me: CurrentUser,
    Path((raw_bank, raw_seed)): Path<(String, String)>,
) -> AppResult<Json<Ghost>> {
    let id = path_id(&raw_bank, "Bank")?;
    let seed = raw_seed
        .parse::<i32>()
        .ok()
        .filter(|s| (1..=MAX_SEED).contains(s))
        .ok_or_else(|| AppError::NotFound(format!("Course {raw_seed} does not exist.")))?;
    if bank_store::owned_name(&st.pool, me.user.id, id).await?.is_none() {
        return Err(AppError::NotFound(format!("Bank {id} does not exist.")));
    }
    let runs = store::finished_runs(&st.pool, me.user.id, Some(id), Some(seed)).await?;
    let pb = match pb_of(runs.iter()) {
        None => None,
        Some(r) => {
            let mut t = 0;
            let gates = store::gate_times(&st.pool, r.id)
                .await?
                .into_iter()
                .map(|(seq, ms, correct)| {
                    t += ms;
                    GhostGate { seq, t_ms: t, correct }
                })
                .collect();
            Some(GhostPb { ride_id: r.id, official_ms: r.official_ms, split_ms: r.split_ms.clone(), gates })
        }
    };
    Ok(Json(Ghost { bank_id: id, seed, pb }))
}

/// GET /api/trophies
pub async fn trophies(State(st): State<AppState>, me: CurrentUser) -> AppResult<Json<Trophies>> {
    let (banks, runs) = all_courses(&st, me.user.id).await?;
    let ids: Vec<i64> = banks.iter().map(|b| b.id).collect();
    let fl = store::fluency_counts(&st.pool, me.user.id, &ids).await?;
    let mut medals = MedalTimes::default();
    for c in banks.iter().flat_map(|b| b.courses.iter()) {
        match c.record.as_ref().and_then(|r| r.medal) {
            Some("diamond") => medals.diamond += 1,
            Some("gold") => medals.gold += 1,
            Some("silver") => medals.silver += 1,
            Some("bronze") => medals.bronze += 1,
            _ => {}
        }
    }
    let titles = [speedrun::TITLE_CLEAN_RUN, speedrun::TITLE_BLITZ, speedrun::TITLE_COMEBACK]
        .into_iter()
        .map(|t| TitleCount { title: t.into(), count: runs.iter().filter(|r| r.titles.iter().any(|x| x == t)).count() as i64 })
        .filter(|t| t.count > 0)
        .collect();
    let banks = banks
        .into_iter()
        .map(|b| TrophyBank {
            bank_id: b.id,
            fluency: fluency_dto(b.item_count, fl.get(&b.id)),
            bank_name: b.name,
            item_count: b.item_count,
            courses: b.courses,
        })
        .collect();
    Ok(Json(Trophies { medals, titles, banks }))
}

fn short(name: &str, max: usize) -> String {
    if name.chars().count() <= max {
        name.to_string()
    } else {
        let mut s: String = name.chars().take(max.saturating_sub(1)).collect();
        s.push('…');
        s
    }
}

fn capitalised(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// GET /api/garage?tz=
pub async fn garage(State(st): State<AppState>, me: CurrentUser, Params(q): Params) -> AppResult<Json<Garage>> {
    let tz = q.get("tz").map(String::as_str);
    let mut fe = FieldErrors::new();
    check_tz(&st, &mut fe, tz).await?;
    fe.check()?;
    let uid = me.user.id;
    let row = store::read_streak(&st.pool, uid, tz).await?;
    let v = streak::view(row.streak, row.today);
    let streak = StreakView {
        current_days: v.current,
        best_days: v.best,
        freezes: v.freezes,
        today_done: v.today_done,
        at_risk: v.at_risk,
        local_date: row.today,
        tz: row.tz,
    };

    // Nudge, first match: ghost close to the next medal -> streak at risk -> most learned-not-fluent.
    let (banks, _) = all_courses(&st, uid).await?;
    let ghost = banks
        .iter()
        .flat_map(|b| b.courses.iter().map(move |c| (b, c)))
        .filter_map(|(b, c)| {
            let t = c.next_medal.as_ref()?;
            let rel = f64::from(t.gap_ms) / f64::from(t.target_ms.max(1));
            (rel <= NUDGE_GAP).then_some((rel, b, c, t))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    let nudge = if let Some((_, b, c, t)) = ghost {
        let secs = (t.gap_ms.max(1) + 999) / 1000;
        Some(Nudge {
            text: format!("Your ghost on {} is {secs} s from {}.", short(&b.name, 80), capitalised(t.medal.unwrap_or("gold"))),
            bank_id: Some(b.id),
            mode: Some("speedrun"),
            seed: Some(c.course.seed),
        })
    } else if v.at_risk {
        Some(Nudge {
            text: format!("Ride 5 gates today to keep your {}-day streak.", v.current),
            bank_id: None,
            mode: None,
            seed: None,
        })
    } else if let Some((bank_id, name, n)) = store::learned_not_fluent(&st.pool, uid).await? {
        Some(Nudge {
            text: format!("{n} learned questions in {} are close to Fluent.", short(&name, 60)),
            bank_id: Some(bank_id),
            mode: Some("classic"),
            seed: None,
        })
    } else {
        None
    };
    Ok(Json(Garage { streak, nudge }))
}
