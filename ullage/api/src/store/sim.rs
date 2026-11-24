//! Deterministic simulator: advance the sim clock hour by hour in one transaction.

use chrono::{DateTime, Datelike, Duration, NaiveDate, Timelike, Utc};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap};

use super::buying::reprice_planned;
use super::inventory::{latest_readings, rates, scheduled_loads, DeliveryScope, TankGallons};
use super::loads::upsert_readings;
use super::reference::tanks;
use super::{clock_for_update, settings, Clock};
use crate::domain::plan_window;
use crate::domain::rng::{draw_noise_milli, hour_draw, price_walk};
use crate::error::{AppError, AppResult};
use crate::model::{LoadStatus, StepLog};

struct ActiveLoad {
    id: i64,
    status: LoadStatus,
    loaded_at: DateTime<Utc>,
    /// (arrival, [(tank, gallons)])
    drops: Vec<(DateTime<Utc>, TankGallons)>,
    delivered_at: DateTime<Utc>,
}

pub async fn step(conn: &mut PgConnection, hours: i32) -> AppResult<Clock> {
    let clk = clock_for_update(conn).await?;
    let s = settings(conn).await?;
    let tank_list = tanks(conn).await?;
    let rate_map = rates(conn).await?;
    let latest = latest_readings(conn).await?;
    let mut level: HashMap<i64, i32> = tank_list
        .iter()
        .map(|t| (t.tank_id, latest.get(&t.tank_id).map_or(0, |r| r.1)))
        .collect();

    let mut active: Vec<ActiveLoad> = scheduled_loads(conn, DeliveryScope::IN_FLIGHT)
        .await?
        .into_iter()
        .filter_map(|l| {
            let status = LoadStatus::parse(&l.status)?;
            let arrivals = l.arrivals(&s);
            let last = arrivals.last().copied().unwrap_or(l.start_at);
            Some(ActiveLoad {
                id: l.load_id,
                status,
                loaded_at: l.start_at + Duration::minutes(i64::from(s.load_minutes)),
                drops: arrivals.into_iter().zip(l.drops).map(|(a, d)| (a, d.2)).collect(),
                delivered_at: last + Duration::minutes(i64::from(s.unload_minutes)),
            })
        })
        .collect();

    let price_rows = sqlx::query!(
        "SELECT DISTINCT ON (terminal_id, supplier_id, product_id) terminal_id, supplier_id, product_id, price_micros
         FROM rack_prices WHERE price_date <= $1
         ORDER BY terminal_id, supplier_id, product_id, price_date DESC",
        clk.now.date_naive()
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut last_price: BTreeMap<(i64, i64, i64), i64> = price_rows
        .into_iter()
        .map(|r| ((r.terminal_id, r.supplier_id, r.product_id), r.price_micros))
        .collect();

    let mut readings: BTreeMap<(i64, DateTime<Utc>), (i32, &'static str)> = BTreeMap::new();
    let mut new_prices: Vec<(i64, i64, i64, NaiveDate, i64)> = Vec::new();
    let mut status_updates: BTreeMap<i64, LoadStatus> = BTreeMap::new();
    let mut events: Vec<(i64, LoadStatus, LoadStatus, DateTime<Utc>)> = Vec::new();
    let mut shift_days: Vec<NaiveDate> = Vec::new();
    let mut deliveries_landed = 0i32;

    for h in 0..hours {
        let t0 = clk.now + Duration::hours(i64::from(h));
        let t1 = t0 + Duration::hours(1);
        let step_index = i64::from(clk.step_count) + i64::from(h);
        // Load progress within (t0, t1].
        let mut drops_this_hour: HashMap<i64, Vec<(DateTime<Utc>, i32)>> = HashMap::new();
        for l in active.iter_mut() {
            if l.status == LoadStatus::Dispatched && l.loaded_at <= t1 {
                events.push((l.id, LoadStatus::Dispatched, LoadStatus::Loaded, l.loaded_at.max(t0)));
                l.status = LoadStatus::Loaded;
                status_updates.insert(l.id, LoadStatus::Loaded);
            }
            let all_arrived = l.drops.iter().all(|(a, _)| *a <= t1);
            if l.status == LoadStatus::Loaded && all_arrived {
                for (arrival, tanks) in &l.drops {
                    let at = (*arrival).max(t0 + Duration::minutes(1));
                    for (tank, gal) in tanks {
                        drops_this_hour.entry(*tank).or_default().push((at, *gal));
                    }
                }
                events.push((l.id, LoadStatus::Loaded, LoadStatus::Delivered, l.delivered_at.max(t0)));
                l.status = LoadStatus::Delivered;
                status_updates.insert(l.id, LoadStatus::Delivered);
                deliveries_landed += 1;
            }
        }
        // Tank draw-down with deterministic noise, deliveries at their arrival minute.
        let hour = usize::try_from(t0.hour()).unwrap_or(0) % 24;
        for t in &tank_list {
            let rate = rate_map.get(&t.tank_id).map_or(0, |r| r[hour]);
            let draw = hour_draw(rate, draw_noise_milli(clk.seed, step_index, t.tank_id));
            let mut cur = level.get(&t.tank_id).copied().unwrap_or(0);
            let mut consumed = 0i32;
            if let Some(ds) = drops_this_hour.get_mut(&t.tank_id) {
                ds.sort();
                for (at, gal) in ds.iter() {
                    let m = i32::try_from((*at - t0).num_minutes().clamp(0, 60)).unwrap_or(0);
                    let part = draw * m / 60 - consumed;
                    consumed += part;
                    cur = ((cur - part).max(0) + gal).min(t.params.capacity_gal);
                    readings.insert((t.tank_id, *at), (cur, "delivery"));
                }
            }
            cur = (cur - (draw - consumed)).max(0);
            level.insert(t.tank_id, cur);
            readings.insert((t.tank_id, t1), (cur, "sim"));
        }
        // New rack prices at the day boundary (seeded random walk).
        if t1.date_naive() != t0.date_naive() {
            let day = t1.date_naive();
            for ((tid, sid, pid), price) in last_price.iter_mut() {
                let key = tid * 1_000 + sid * 10 + pid;
                *price = price_walk(*price, clk.seed, i64::from(day.num_days_from_ce()), key);
                new_prices.push((*tid, *sid, *pid, day, *price));
            }
        }
        // Driver shifts for a new plan day.
        let (w0, _) = plan_window(t0, s.plan_window_start_hour_utc);
        let (w1, _) = plan_window(t1, s.plan_window_start_hour_utc);
        if w1 != w0 {
            shift_days.push(w1.date_naive());
        }
    }
    let end = clk.now + Duration::hours(i64::from(hours));

    // ---- bulk writes
    let (mut rt, mut ra, mut rg, mut rs) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for ((tank, at), (g, src)) in &readings {
        rt.push(*tank);
        ra.push(*at);
        rg.push(*g);
        rs.push((*src).to_string());
    }
    upsert_readings(conn, &rt, &ra, &rg, &rs).await?;

    let mut prices_changed = 0i32;
    if !new_prices.is_empty() {
        let pt: Vec<i64> = new_prices.iter().map(|p| p.0).collect();
        let ps: Vec<i64> = new_prices.iter().map(|p| p.1).collect();
        let pp: Vec<i64> = new_prices.iter().map(|p| p.2).collect();
        let pd: Vec<NaiveDate> = new_prices.iter().map(|p| p.3).collect();
        let pm: Vec<i64> = new_prices.iter().map(|p| p.4).collect();
        let r = sqlx::query!(
            "INSERT INTO rack_prices (terminal_id, supplier_id, product_id, price_date, price_micros)
             SELECT * FROM UNNEST($1::int8[], $2::int8[], $3::int8[], $4::date[], $5::int8[])
             ON CONFLICT (terminal_id, supplier_id, product_id, price_date) DO NOTHING",
            &pt,
            &ps,
            &pp,
            &pd,
            &pm
        )
        .execute(&mut *conn)
        .await?;
        prices_changed = i32::try_from(r.rows_affected()).unwrap_or(0);
        reprice_planned(conn, end.date_naive()).await?;
    }
    for d in shift_days {
        crate::seed::insert_shifts_for_day(conn, d).await?;
    }
    if !status_updates.is_empty() {
        let ids: Vec<i64> = status_updates.keys().copied().collect();
        let sts: Vec<String> = status_updates.values().map(|s| s.as_str().to_string()).collect();
        sqlx::query!(
            "UPDATE loads SET status = u.s, version = loads.version + 1, updated_at = now()
             FROM UNNEST($1::int8[], $2::text[]) AS u(id, s) WHERE loads.id = u.id",
            &ids,
            &sts
        )
        .execute(&mut *conn)
        .await?;
    }
    if !events.is_empty() {
        sqlx::query!(
            "INSERT INTO load_events (load_id, from_status, to_status, at, user_id)
             SELECT id, f, t, a, NULL FROM UNNEST($1::int8[], $2::text[], $3::text[], $4::timestamptz[]) AS u(id, f, t, a)",
            &events.iter().map(|e| e.0).collect::<Vec<_>>(),
            &events.iter().map(|e| e.1.as_str().to_string()).collect::<Vec<_>>(),
            &events.iter().map(|e| e.2.as_str().to_string()).collect::<Vec<_>>(),
            &events.iter().map(|e| e.3).collect::<Vec<_>>()
        )
        .execute(&mut *conn)
        .await?;
    }

    let below = tank_list.iter().filter(|t| level.get(&t.tank_id).copied().unwrap_or(0) < t.params.safety_gal).count();
    let dry = tank_list.iter().filter(|t| level.get(&t.tank_id).copied().unwrap_or(0) == 0).count();
    let log = StepLog {
        from: clk.now,
        to: end,
        deliveries_landed,
        tanks_below_safety: i32::try_from(below).unwrap_or(0),
        tanks_run_dry: i32::try_from(dry).unwrap_or(0),
        rack_prices_changed: prices_changed,
    };
    let log_json = serde_json::to_value(&log).map_err(AppError::internal)?;
    sqlx::query!(
        "UPDATE sim_clock SET now_at = $1, step_count = step_count + $2, last_step = $3, updated_at = now() WHERE id = 1",
        end,
        hours,
        log_json
    )
    .execute(&mut *conn)
    .await?;
    Ok(Clock { now: end, seed: clk.seed, step_count: clk.step_count + hours, last_step: Some(log) })
}
