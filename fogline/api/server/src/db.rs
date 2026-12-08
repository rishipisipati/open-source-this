//! Database access. Every query is a compile-checked `sqlx::query!` with bind
//! parameters; batch writes go through `UNNEST` so one statement writes many rows.

use chrono::{DateTime, Utc};
use fogline_engine::bench::AggRow;
use fogline_engine::moments::{Moment, Thresholds};
use fogline_engine::tick::{Inventory, Tick};
use fogline_engine::Analysis;
use serde_json::Value;
use sqlx::{PgExecutor, PgPool};

fn i16c(v: i32) -> i16 {
    v.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
}

/// Upserts ticks (last write in a second wins). One statement for any number of rows.
pub async fn upsert_ticks<'e>(
    db: impl PgExecutor<'e>,
    match_id: i64,
    ticks: &[Tick],
) -> sqlx::Result<()> {
    if ticks.is_empty() {
        return Ok(());
    }
    macro_rules! col32 {
        ($f:ident) => {
            ticks.iter().map(|t| t.$f).collect::<Vec<i32>>()
        };
    }
    macro_rules! col16 {
        ($f:ident) => {
            ticks.iter().map(|t| i16c(t.$f)).collect::<Vec<i16>>()
        };
    }
    sqlx::query!(
        r#"INSERT INTO ticks (match_id, t, game_time, gold, gold_reliable, gold_unreliable, gold_from_hero_kills,
               gold_from_creep_kills, gold_from_income, gold_from_shared, net_worth, buyback_cost, health, max_health,
               mana, max_mana, kills, deaths, assists, last_hits, denies, kill_streak, gpm, xpm, level,
               respawn_seconds, buyback_cooldown, radiant_score, dire_score, alive, daytime)
           SELECT $1, * FROM UNNEST($2::int4[], $3::int4[], $4::int4[], $5::int4[], $6::int4[], $7::int4[], $8::int4[],
               $9::int4[], $10::int4[], $11::int4[], $12::int4[], $13::int4[], $14::int4[], $15::int4[], $16::int4[],
               $17::int2[], $18::int2[], $19::int2[], $20::int2[], $21::int2[], $22::int2[], $23::int2[], $24::int2[],
               $25::int2[], $26::int2[], $27::int2[], $28::int2[], $29::int2[], $30::bool[], $31::bool[])
           ON CONFLICT (match_id, t) DO UPDATE SET
               game_time = EXCLUDED.game_time, gold = EXCLUDED.gold, gold_reliable = EXCLUDED.gold_reliable,
               gold_unreliable = EXCLUDED.gold_unreliable, gold_from_hero_kills = EXCLUDED.gold_from_hero_kills,
               gold_from_creep_kills = EXCLUDED.gold_from_creep_kills, gold_from_income = EXCLUDED.gold_from_income,
               gold_from_shared = EXCLUDED.gold_from_shared, net_worth = EXCLUDED.net_worth,
               buyback_cost = EXCLUDED.buyback_cost, health = EXCLUDED.health, max_health = EXCLUDED.max_health,
               mana = EXCLUDED.mana, max_mana = EXCLUDED.max_mana, kills = EXCLUDED.kills, deaths = EXCLUDED.deaths,
               assists = EXCLUDED.assists, last_hits = EXCLUDED.last_hits, denies = EXCLUDED.denies,
               kill_streak = EXCLUDED.kill_streak, gpm = EXCLUDED.gpm, xpm = EXCLUDED.xpm, level = EXCLUDED.level,
               respawn_seconds = EXCLUDED.respawn_seconds, buyback_cooldown = EXCLUDED.buyback_cooldown,
               radiant_score = EXCLUDED.radiant_score, dire_score = EXCLUDED.dire_score, alive = EXCLUDED.alive,
               daytime = EXCLUDED.daytime"#,
        match_id,
        &col32!(t),
        &col32!(game_time),
        &col32!(gold),
        &col32!(gold_reliable),
        &col32!(gold_unreliable),
        &col32!(gold_from_hero_kills),
        &col32!(gold_from_creep_kills),
        &col32!(gold_from_income),
        &col32!(gold_from_shared),
        &col32!(net_worth),
        &col32!(buyback_cost),
        &col32!(health),
        &col32!(max_health),
        &col32!(mana),
        &col32!(max_mana),
        &col16!(kills),
        &col16!(deaths),
        &col16!(assists),
        &col16!(last_hits),
        &col16!(denies),
        &col16!(kill_streak),
        &col16!(gpm),
        &col16!(xpm),
        &col16!(level),
        &col16!(respawn_seconds),
        &col16!(buyback_cooldown),
        &col16!(radiant_score),
        &col16!(dire_score),
        &ticks.iter().map(|t| t.alive).collect::<Vec<bool>>(),
        &ticks.iter().map(|t| t.daytime).collect::<Vec<bool>>(),
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Maps a row with every `ticks` column to a `Tick` (works for any query! record type).
macro_rules! tick_from_row {
    ($r:ident) => {
        Tick {
            t: $r.t,
            game_time: $r.game_time,
            gold: $r.gold,
            gold_reliable: $r.gold_reliable,
            gold_unreliable: $r.gold_unreliable,
            gold_from_hero_kills: $r.gold_from_hero_kills,
            gold_from_creep_kills: $r.gold_from_creep_kills,
            gold_from_income: $r.gold_from_income,
            gold_from_shared: $r.gold_from_shared,
            net_worth: $r.net_worth,
            buyback_cost: $r.buyback_cost,
            health: $r.health,
            max_health: $r.max_health,
            mana: $r.mana,
            max_mana: $r.max_mana,
            kills: $r.kills.into(),
            deaths: $r.deaths.into(),
            assists: $r.assists.into(),
            last_hits: $r.last_hits.into(),
            denies: $r.denies.into(),
            kill_streak: $r.kill_streak.into(),
            gpm: $r.gpm.into(),
            xpm: $r.xpm.into(),
            level: $r.level.into(),
            respawn_seconds: $r.respawn_seconds.into(),
            buyback_cooldown: $r.buyback_cooldown.into(),
            radiant_score: $r.radiant_score.into(),
            dire_score: $r.dire_score.into(),
            alive: $r.alive,
            daytime: $r.daytime,
        }
    };
}

/// Latest tick at or before `t` (backward primary-key scan).
pub async fn load_ticks_at<'e>(
    db: impl PgExecutor<'e>,
    match_id: i64,
    t: i32,
) -> sqlx::Result<Option<Tick>> {
    let row = sqlx::query!(
        r#"SELECT t, game_time, gold, gold_reliable, gold_unreliable, gold_from_hero_kills, gold_from_creep_kills,
                  gold_from_income, gold_from_shared, net_worth, buyback_cost, health, max_health, mana, max_mana,
                  kills, deaths, assists, last_hits, denies, kill_streak, gpm, xpm, level, respawn_seconds,
                  buyback_cooldown, radiant_score, dire_score, alive, daytime
           FROM ticks WHERE match_id = $1 AND t <= $2 ORDER BY t DESC LIMIT 1"#,
        match_id,
        t
    )
    .fetch_optional(db)
    .await?;
    Ok(row.map(|r| tick_from_row!(r)))
}

pub async fn load_ticks<'e>(db: impl PgExecutor<'e>, match_id: i64) -> sqlx::Result<Vec<Tick>> {
    let rows = sqlx::query!(
        r#"SELECT t, game_time, gold, gold_reliable, gold_unreliable, gold_from_hero_kills, gold_from_creep_kills,
                  gold_from_income, gold_from_shared, net_worth, buyback_cost, health, max_health, mana, max_mana,
                  kills, deaths, assists, last_hits, denies, kill_streak, gpm, xpm, level, respawn_seconds,
                  buyback_cooldown, radiant_score, dire_score, alive, daytime
           FROM ticks WHERE match_id = $1 ORDER BY t"#,
        match_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| tick_from_row!(r)).collect())
}

/// Slots are passed as comma-joined strings (empty = NULL) because UNNEST would flatten
/// a 2-D array; item names never contain commas.
fn csv(items: &[Option<String>]) -> String {
    items
        .iter()
        .map(|s| s.as_deref().unwrap_or(""))
        .collect::<Vec<_>>()
        .join(",")
}

fn from_csv<const N: usize>(s: &str) -> [Option<String>; N] {
    let mut out: [Option<String>; N] = std::array::from_fn(|_| None);
    for (i, part) in s.split(',').take(N).enumerate() {
        if !part.is_empty() {
            out[i] = Some(part.to_string());
        }
    }
    out
}

pub async fn upsert_inventory<'e>(
    db: impl PgExecutor<'e>,
    match_id: i64,
    log: &[(i32, Inventory)],
) -> sqlx::Result<()> {
    if log.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        r#"INSERT INTO inventory_states (match_id, t, slots, stash, teleport, neutral)
           SELECT $1, u.t, string_to_array(u.slots, ',', ''), string_to_array(u.stash, ',', ''),
                  NULLIF(u.tp, ''), NULLIF(u.nt, '')
           FROM UNNEST($2::int4[], $3::text[], $4::text[], $5::text[], $6::text[]) AS u(t, slots, stash, tp, nt)
           ON CONFLICT (match_id, t) DO UPDATE SET slots = EXCLUDED.slots, stash = EXCLUDED.stash,
               teleport = EXCLUDED.teleport, neutral = EXCLUDED.neutral"#,
        match_id,
        &log.iter().map(|e| e.0).collect::<Vec<i32>>(),
        &log.iter().map(|e| csv(&e.1.slots)).collect::<Vec<String>>(),
        &log.iter().map(|e| csv(&e.1.stash)).collect::<Vec<String>>(),
        &log.iter().map(|e| e.1.teleport.clone().unwrap_or_default()).collect::<Vec<String>>(),
        &log.iter().map(|e| e.1.neutral.clone().unwrap_or_default()).collect::<Vec<String>>(),
    )
    .execute(db)
    .await?;
    Ok(())
}

fn inventory_from_row(
    slots: &str,
    stash: &str,
    tp: Option<String>,
    neutral: Option<String>,
) -> Inventory {
    Inventory {
        slots: from_csv::<9>(slots),
        stash: from_csv::<6>(stash),
        teleport: tp,
        neutral,
    }
}

pub async fn load_inventory<'e>(
    db: impl PgExecutor<'e>,
    match_id: i64,
) -> sqlx::Result<Vec<(i32, Inventory)>> {
    let rows = sqlx::query!(
        r#"SELECT t, array_to_string(slots, ',', '') AS "slots!", array_to_string(stash, ',', '') AS "stash!", teleport, neutral
           FROM inventory_states WHERE match_id = $1 ORDER BY t"#,
        match_id
    )
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.t,
                inventory_from_row(&r.slots, &r.stash, r.teleport, r.neutral),
            )
        })
        .collect())
}

/// Inventory in force at second `t` (latest change at or before it).
pub async fn inventory_at<'e>(
    db: impl PgExecutor<'e>,
    match_id: i64,
    t: i32,
) -> sqlx::Result<Inventory> {
    let row = sqlx::query!(
        r#"SELECT array_to_string(slots, ',', '') AS "slots!", array_to_string(stash, ',', '') AS "stash!", teleport, neutral
           FROM inventory_states WHERE match_id = $1 AND t <= $2 ORDER BY t DESC LIMIT 1"#,
        match_id,
        t
    )
    .fetch_optional(db)
    .await?;
    Ok(row
        .map(|r| inventory_from_row(&r.slots, &r.stash, r.teleport, r.neutral))
        .unwrap_or_default())
}

pub async fn upsert_abilities<'e>(
    db: impl PgExecutor<'e>,
    match_id: i64,
    rows: &[(i32, Value)],
) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        r#"INSERT INTO ability_states (match_id, t, abilities)
           SELECT $1, u.t, u.a::jsonb FROM UNNEST($2::int4[], $3::text[]) AS u(t, a)
           ON CONFLICT (match_id, t) DO UPDATE SET abilities = EXCLUDED.abilities"#,
        match_id,
        &rows.iter().map(|r| r.0).collect::<Vec<i32>>(),
        &rows
            .iter()
            .map(|r| r.1.to_string())
            .collect::<Vec<String>>(),
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn upsert_raw<'e>(
    db: impl PgExecutor<'e>,
    match_id: i64,
    rows: &[(i32, DateTime<Utc>, Value)],
) -> sqlx::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        r#"INSERT INTO gsi_raw (match_id, t, received_at, payload)
           SELECT $1, u.t, u.r, u.p::jsonb FROM UNNEST($2::int4[], $3::timestamptz[], $4::text[]) AS u(t, r, p)
           ON CONFLICT (match_id, t) DO UPDATE SET received_at = EXCLUDED.received_at, payload = EXCLUDED.payload"#,
        match_id,
        &rows.iter().map(|r| r.0).collect::<Vec<i32>>(),
        &rows.iter().map(|r| r.1).collect::<Vec<DateTime<Utc>>>(),
        &rows.iter().map(|r| r.2.to_string()).collect::<Vec<String>>(),
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Keeps raw payloads only for the newest `keep` matches.
pub async fn prune_raw(db: &PgPool, keep: i64) -> sqlx::Result<()> {
    sqlx::query!(
        "DELETE FROM gsi_raw WHERE match_id NOT IN (SELECT id FROM matches ORDER BY started_at DESC LIMIT $1)",
        keep
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Complete-match aggregates, newest first, optionally for one hero and without one match.
pub async fn agg_rows(
    db: &PgPool,
    hero_id: Option<i32>,
    exclude: Option<i64>,
) -> sqlx::Result<Vec<AggRow>> {
    let rows = sqlx::query!(
        r#"SELECT id, hero_id, hero_name, started_at, duration_s, kills, deaths, assists, last_hits, lh10, gpm,
                  nw_at_20, deaths_laning, deaths_mid, deaths_late
           FROM matches
           WHERE status = 'complete' AND ($1::int4 IS NULL OR hero_id = $1) AND ($2::int8 IS NULL OR id <> $2)
           ORDER BY started_at DESC, id DESC"#,
        hero_id,
        exclude
    )
    .fetch_all(db)
    .await?;
    let z = |v: Option<i16>| v.map(i32::from).unwrap_or(0);
    Ok(rows
        .into_iter()
        .map(|r| AggRow {
            match_id: r.id,
            hero_id: r.hero_id.into(),
            hero_name: r.hero_name,
            started_at: r
                .started_at
                .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            duration_s: r.duration_s,
            kills: z(r.kills),
            deaths: z(r.deaths),
            assists: z(r.assists),
            last_hits: z(r.last_hits),
            lh10: r.lh10.map(i32::from),
            gpm: z(r.gpm),
            nw_at_20: r.nw_at_20,
            deaths_laning: z(r.deaths_laning),
            deaths_mid: z(r.deaths_mid),
            deaths_late: z(r.deaths_late),
        })
        .collect())
}

/// Net-worth curves of complete matches on a hero (for the benchmark band).
pub async fn nw_curves(
    db: &PgPool,
    hero_id: i32,
    exclude: Option<i64>,
) -> sqlx::Result<Vec<Vec<i32>>> {
    sqlx::query_scalar!(
        r#"SELECT c.nw_per_min FROM match_curves c JOIN matches m ON m.id = c.match_id
           WHERE m.status = 'complete' AND m.hero_id = $1::int4 AND ($2::int8 IS NULL OR m.id <> $2)"#,
        hero_id,
        exclude
    )
    .fetch_all(db)
    .await
}

/// (item, t) first purchases on a hero across complete matches (item medians).
pub async fn hero_item_rows(
    db: &PgPool,
    hero_id: i32,
    exclude: Option<i64>,
) -> sqlx::Result<Vec<(String, i32)>> {
    let rows = sqlx::query!(
        r#"SELECT i.item, i.t FROM match_items i JOIN matches m ON m.id = i.match_id
           WHERE i.hero_id = $1 AND m.status = 'complete' AND ($2::int8 IS NULL OR i.match_id <> $2)"#,
        i16c(hero_id),
        exclude
    )
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|r| (r.item, r.t)).collect())
}

pub async fn load_thresholds(db: &PgPool) -> sqlx::Result<Thresholds> {
    let v = sqlx::query_scalar!("SELECT thresholds FROM app_settings WHERE id = 1")
        .fetch_optional(db)
        .await?;
    Ok(v.map(|v| Thresholds::from_stored(&v)).unwrap_or_default())
}

#[allow(clippy::too_many_arguments)]
pub fn moment_from_row(
    id: i64,
    kind: &str,
    title: String,
    rule: String,
    start_t: i32,
    end_t: i32,
    actual: Value,
    threshold: Value,
    evidence: Value,
    samples: Value,
) -> Option<Moment> {
    let kind = fogline_engine::moments::Kind::parse(kind)?;
    Some(Moment {
        id: Some(id),
        kind,
        severity: kind.severity(),
        title,
        rule,
        start_t,
        end_t,
        open: false,
        actual: serde_json::from_value(actual).ok()?,
        threshold: serde_json::from_value(threshold).ok()?,
        evidence,
        samples: serde_json::from_value(samples).unwrap_or_default(),
    })
}

pub struct FinalizeArgs<'a> {
    pub match_id: i64,
    pub hero_id: i32,
    pub analysis: &'a Analysis,
    pub status: &'static str,
    pub result: &'static str,
    pub reason: &'static str,
    pub ended_at: DateTime<Utc>,
    pub last_packet_at: DateTime<Utc>,
    pub thresholds: &'a Thresholds,
}

/// One transaction: replace derived rows (curves, deaths, items, moments) and write the
/// aggregates. Safe to re-run.
pub async fn write_finalization(db: &PgPool, a: FinalizeArgs<'_>) -> sqlx::Result<()> {
    let an = a.analysis;
    let agg = &an.aggregates;
    let tbl = fogline_engine::constants::table();
    let mut tx = db.begin().await?;
    let id = a.match_id;
    sqlx::query!("DELETE FROM match_curves WHERE match_id = $1", id)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("DELETE FROM match_deaths WHERE match_id = $1", id)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("DELETE FROM match_items WHERE match_id = $1", id)
        .execute(&mut *tx)
        .await?;
    sqlx::query!("DELETE FROM moments WHERE match_id = $1", id)
        .execute(&mut *tx)
        .await?;
    sqlx::query!(
        "INSERT INTO match_curves (match_id, nw_per_min, lh_per_min) VALUES ($1, $2, $3)",
        id,
        &an.curves.nw_per_min,
        &an.curves
            .lh_per_min
            .iter()
            .map(|v| i16c(*v))
            .collect::<Vec<i16>>()
    )
    .execute(&mut *tx)
    .await?;
    if !an.deaths.is_empty() {
        sqlx::query!(
            r#"INSERT INTO match_deaths (match_id, t, gold_lost, respawn_t, buyback_t)
               SELECT $1, u.t, u.g, NULLIF(u.r, -2147483648), NULLIF(u.b, -2147483648)
               FROM UNNEST($2::int4[], $3::int4[], $4::int4[], $5::int4[]) AS u(t, g, r, b)
               ON CONFLICT DO NOTHING"#,
            id,
            &an.deaths.iter().map(|d| d.t).collect::<Vec<i32>>(),
            &an.deaths.iter().map(|d| d.gold_lost).collect::<Vec<i32>>(),
            &an.deaths
                .iter()
                .map(|d| d.respawn_t.unwrap_or(i32::MIN))
                .collect::<Vec<i32>>(),
            &an.deaths
                .iter()
                .map(|d| d.buyback_t.unwrap_or(i32::MIN))
                .collect::<Vec<i32>>(),
        )
        .execute(&mut *tx)
        .await?;
    }
    if !an.purchases.is_empty() {
        sqlx::query!(
            r#"INSERT INTO match_items (match_id, hero_id, item, t, cost)
               SELECT $1, $2, u.item, u.t, u.cost FROM UNNEST($3::text[], $4::int4[], $5::int4[]) AS u(item, t, cost)
               ON CONFLICT DO NOTHING"#,
            id,
            i16c(a.hero_id),
            &an.purchases.iter().map(|p| p.name.clone()).collect::<Vec<String>>(),
            &an.purchases.iter().map(|p| p.t).collect::<Vec<i32>>(),
            &an.purchases.iter().map(|p| tbl.item_cost(&p.name)).collect::<Vec<i32>>(),
        )
        .execute(&mut *tx)
        .await?;
    }
    if !an.moments.is_empty() {
        let ms = &an.moments;
        let js = |f: &dyn Fn(&Moment) -> String| ms.iter().map(f).collect::<Vec<String>>();
        sqlx::query!(
            r#"INSERT INTO moments (match_id, kind, severity, title, rule, start_t, end_t, actual, threshold, evidence, samples)
               SELECT $1, u.k, u.s, u.ti, u.ru, u.st, u.en, u.a::jsonb, u.th::jsonb, u.ev::jsonb, u.sa::jsonb
               FROM UNNEST($2::text[], $3::text[], $4::text[], $5::text[], $6::int4[], $7::int4[],
                           $8::text[], $9::text[], $10::text[], $11::text[]) AS u(k, s, ti, ru, st, en, a, th, ev, sa)
               ON CONFLICT (match_id, kind, start_t) DO NOTHING"#,
            id,
            &js(&|m| m.kind.as_str().to_string()),
            &js(&|m| m.severity.as_str().to_string()),
            &js(&|m| m.title.clone()),
            &js(&|m| m.rule.clone()),
            &ms.iter().map(|m| m.start_t).collect::<Vec<i32>>(),
            &ms.iter().map(|m| m.end_t).collect::<Vec<i32>>(),
            &js(&|m| serde_json::to_string(&m.actual).unwrap_or_default()),
            &js(&|m| serde_json::to_string(&m.threshold).unwrap_or_default()),
            &js(&|m| m.evidence.to_string()),
            &js(&|m| serde_json::to_string(&m.samples).unwrap_or_default()),
        )
        .execute(&mut *tx)
        .await?;
    }
    let thresholds_json = serde_json::to_value(a.thresholds).unwrap_or(Value::Null);
    sqlx::query!(
        r#"UPDATE matches SET status = ($2::text)::match_status, result = ($3::text)::match_result, ended_reason = $4,
               ended_at = $5, last_packet_at = $6, duration_s = $7, kills = $8, deaths = $9, assists = $10,
               last_hits = $11, denies = $12, lh10 = $13, dn10 = $14, gpm = $15, xpm = $16, net_worth_end = $17,
               nw_at_20 = $18, gold_lost_deaths = $19, buybacks = $20, deaths_laning = $21, deaths_mid = $22,
               deaths_late = $23, moments_count = $24, thresholds_used = $25
           WHERE id = $1"#,
        id,
        a.status,
        a.result,
        a.reason,
        a.ended_at,
        a.last_packet_at,
        agg.duration_s,
        i16c(agg.kills),
        i16c(agg.deaths),
        i16c(agg.assists),
        i16c(agg.last_hits),
        i16c(agg.denies),
        agg.lh10.map(i16c),
        agg.dn10.map(i16c),
        i16c(agg.gpm),
        i16c(agg.xpm),
        agg.net_worth_end,
        agg.nw_at_20,
        agg.gold_lost_deaths,
        i16c(agg.buybacks),
        i16c(agg.deaths_laning),
        i16c(agg.deaths_mid),
        i16c(agg.deaths_late),
        i16c(an.moments.len() as i32),
        thresholds_json,
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

#[cfg(test)]
#[allow(clippy::needless_range_loop)]
mod tests {
    use super::*;

    #[test]
    fn csv_roundtrip_keeps_empty_slots() {
        let slots: [Option<String>; 9] =
            std::array::from_fn(|i| (i % 3 == 0).then(|| format!("item_{i}")));
        let s = csv(&slots);
        assert_eq!(s, "item_0,,,item_3,,,item_6,,");
        assert_eq!(from_csv::<9>(&s), slots);
    }
}
