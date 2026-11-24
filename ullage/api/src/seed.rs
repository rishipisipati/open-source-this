//! Deterministic demo data. Reference data (region, sites, tanks, terminals, suppliers,
//! contracts, trucks, drivers, sales rates) is fixed; dynamic data (clock, shifts, rack prices,
//! readings, loads) is regenerated from the seed by `reset`. Same seed = same data.

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use sqlx::{PgConnection, PgPool};
use std::collections::BTreeMap;

use crate::config::Config;
use crate::domain::buy::{rank, Candidate, PriceInfo};
use crate::domain::geo::{route_freight, LatLon};
use crate::domain::rng::{keyed, price_walk, range_from, Rng};
use crate::domain::split::split_standard;
use crate::domain::trip::{plan_trip, Stop};
use crate::domain::{at_hour, plan_window, PlanSettings, SNAP_MINUTES};
use crate::error::{AppError, AppResult};
use crate::http::auth::hash_new_password;
use crate::model::{LoadStatus, Severity, SupplierRef, TerminalRef};
use crate::store::inventory::{rates, DeliveryScope, Snapshot};
use crate::store::loads::{advance_load, create_load, insert_loads, update_load, CreateSpec, DropSpec, NewDrop, NewEvent, NewLoad};
use crate::store::reference::tanks;
use crate::store::{clock, settings};

/// Fixed seed for reference data (independent of the simulator seed).
const REFERENCE_SEED: i64 = 20_261_123;

const CITIES: [&str; 24] = [
    "Northgate", "Brookfield", "Alder Falls", "Cedar Bend", "Millbrook", "Harrow", "Kestrel Park", "Lindon",
    "Marrowgate", "Oakhurst", "Pell City", "Quarry Hill", "Redwater", "Stonebridge", "Tamsworth", "Upton Vale",
    "Westmere", "Yarrow", "Ashby", "Bellmont", "Cobb Crossing", "Dunmore", "Elm Ridge", "Fairhaven",
];

/// (code, name, city, lat, lon)
const TERMINALS: [(&str, &str, &str, f64, f64); 5] = [
    ("BRK", "Terminal Brook", "Brookfield", 41.9001, -87.3302),
    ("HRB", "Harbor Point Terminal", "Port Marren", 41.5520, -87.4410),
    ("MDW", "Meadow Junction Terminal", "Meadow Junction", 41.6150, -88.1630),
    ("PIK", "Pike River Terminal", "Pike River", 42.2210, -87.8890),
    ("SLT", "Salt Creek Terminal", "Salt Creek", 41.8350, -88.3470),
];

const SUPPLIERS: [&str; 4] = ["Eastline Supply", "Ridgeway Fuels", "Calder Refining", "Pinemark Energy"];

/// Supplier indexes per terminal index.
const TERMINAL_SUPPLIERS: [&[usize]; 5] = [&[0, 1, 3], &[0, 2], &[1, 2, 3], &[0, 3], &[1, 2]];

/// (code, name, tax micros/gal, base rack micros, contract allocation gal)
const PRODUCTS: [(&str, &str, i64, i64, i32); 3] = [
    ("regular", "Regular", 184_000, 2_290_000, 420_000),
    ("premium", "Premium", 184_000, 2_840_000, 120_000),
    ("diesel", "Diesel", 244_000, 2_560_000, 220_000),
];

const TERMINAL_OFFSET: [i64; 5] = [0, -15_000, 8_000, -4_000, 11_000];
const SUPPLIER_OFFSET: [i64; 4] = [0, 6_000, -4_000, -7_000];

/// (code, compartment capacities, driver)
const TRUCKS: [(&str, &[i32], &str); 6] = [
    ("T-01", &[1800, 1800, 1800, 1800, 1800], "M. Lindqvist"),
    ("T-02", &[1800, 1800, 1800, 1800, 1800], "A. Petrov"),
    ("T-03", &[1800, 1800, 1800, 1800, 1800], "J. Alvarez"),
    ("T-04", &[1800, 1800, 1800, 1800, 1800], "R. Okafor"),
    ("T-05", &[2200, 2200, 2200, 2200], "S. Nakamura"),
    ("T-06", &[1500, 1500, 1500, 1500, 1500, 1500], "K. Brennan"),
];

/// Shift template per truck index: (start hour, duration hours, limit minutes); None = off.
const SHIFT_TEMPLATE: [Option<(u32, i64, i32)>; 6] = [
    Some((5, 12, 720)),
    Some((5, 12, 720)),
    Some((6, 12, 660)),
    Some((5, 12, 720)),
    None,
    Some((14, 12, 600)),
];

/// Hour-of-day sales profile (percent of the average hour).
const PROFILE: [i32; 24] = [
    30, 25, 20, 20, 30, 60, 110, 150, 160, 130, 110, 110, 120, 115, 110, 120, 150, 160, 140, 110, 90, 70, 50, 40,
];

/// Seed on startup when SEED_DEMO=true: create the demo admin if missing, and the reference
/// + dynamic data if the database is empty. Never wipes existing data.
pub async fn ensure_seeded(pool: &PgPool, cfg: &Config) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query!("SELECT pg_advisory_xact_lock(4242)").execute(&mut *tx).await?;
    let admin_id = ensure_admin(&mut tx, cfg).await?;
    let have = sqlx::query_scalar!(r#"SELECT COUNT(*) AS "n!" FROM products"#).fetch_one(&mut *tx).await?;
    if have == 0 {
        tracing::info!("seeding reference data");
        insert_reference(&mut tx, cfg.sim_start).await?;
        reset(&mut tx, cfg.sim_seed, cfg.sim_start, admin_id).await?;
    }
    tx.commit().await?;
    Ok(())
}

async fn ensure_admin(conn: &mut PgConnection, cfg: &Config) -> AppResult<Option<i64>> {
    let (Some(email), Some(password)) = (&cfg.demo_admin_email, &cfg.demo_admin_password) else {
        return Ok(None);
    };
    if let Some(id) = sqlx::query_scalar!("SELECT id FROM users WHERE email = $1", email)
        .fetch_optional(&mut *conn)
        .await?
    {
        return Ok(Some(id));
    }
    let pw = password.clone();
    let hash = tokio::task::spawn_blocking(move || hash_new_password(&pw))
        .await
        .map_err(AppError::internal)??;
    let id = sqlx::query_scalar!(
        "INSERT INTO users (email, name, password_hash) VALUES ($1, $2, $3) RETURNING id",
        email,
        cfg.demo_admin_name,
        hash
    )
    .fetch_one(&mut *conn)
    .await?;
    tracing::info!(email = %email, "created demo admin");
    Ok(Some(id))
}

fn round6(v: f64) -> f64 {
    (v * 1_000_000.0).round() / 1_000_000.0
}

fn last_day_of_next_month(d: NaiveDate) -> NaiveDate {
    let (y, m) = if d.month() >= 11 { (d.year() + 1, d.month() - 10) } else { (d.year(), d.month() + 2) };
    NaiveDate::from_ymd_opt(y, m, 1).and_then(|f| f.pred_opt()).unwrap_or(d)
}

async fn insert_reference(conn: &mut PgConnection, start: DateTime<Utc>) -> AppResult<()> {
    let s = PlanSettings::default();
    sqlx::query!(
        "INSERT INTO plan_settings (id, road_factor_milli, freight_micros_per_gal_km) VALUES (1, $1, $2)
         ON CONFLICT (id) DO NOTHING",
        s.road_factor_milli,
        s.freight_micros_per_gal_km
    )
    .execute(&mut *conn)
    .await?;
    let (codes, names, taxes): (Vec<String>, Vec<String>, Vec<i64>) = (
        PRODUCTS.iter().map(|p| p.0.to_string()).collect(),
        PRODUCTS.iter().map(|p| p.1.to_string()).collect(),
        PRODUCTS.iter().map(|p| p.2).collect(),
    );
    sqlx::query!(
        "INSERT INTO products (code, name, tax_micros_per_gal) SELECT * FROM UNNEST($1::text[], $2::text[], $3::int8[])",
        &codes,
        &names,
        &taxes
    )
    .execute(&mut *conn)
    .await?;
    let product_ids: Vec<i64> = sqlx::query_scalar!("SELECT id FROM products ORDER BY id").fetch_all(&mut *conn).await?;

    // Sites: deterministic positions in a fictional region.
    let mut rng = Rng::new(REFERENCE_SEED);
    let mut s_code = Vec::new();
    let mut s_name = Vec::new();
    let mut s_city = Vec::new();
    let mut s_lat = Vec::new();
    let mut s_lon = Vec::new();
    for (i, city) in CITIES.iter().enumerate() {
        let n = i + 1;
        s_code.push(format!("#{n:02}"));
        s_name.push(format!("{city} #{n:02}"));
        s_city.push(city.to_string());
        s_lat.push(round6(41.55 + rng.range(0, 600_000) as f64 / 1_000_000.0));
        s_lon.push(round6(-88.20 + rng.range(0, 750_000) as f64 / 1_000_000.0));
    }
    sqlx::query!(
        "INSERT INTO sites (code, name, city, lat, lon)
         SELECT c, n, ci, la::numeric(9,6), lo::numeric(9,6)
         FROM UNNEST($1::text[], $2::text[], $3::text[], $4::float8[], $5::float8[]) AS u(c, n, ci, la, lo)",
        &s_code,
        &s_name,
        &s_city,
        &s_lat,
        &s_lon
    )
    .execute(&mut *conn)
    .await?;
    let site_ids: Vec<i64> = sqlx::query_scalar!("SELECT id FROM sites ORDER BY code").fetch_all(&mut *conn).await?;

    // Tanks: regular everywhere, premium at 3 of 4 sites, diesel at 2 of 3.
    let (mut t_site, mut t_prod, mut t_cap, mut t_safe, mut t_target, mut t_base) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (i, sid) in site_ids.iter().enumerate() {
        let mut push = |pid: i64, cap: i32, safe: i32, target: i32, base: i32| {
            t_site.push(*sid);
            t_prod.push(pid);
            t_cap.push(cap);
            t_safe.push(safe);
            t_target.push(target);
            t_base.push(base);
        };
        if i % 2 == 0 {
            push(product_ids[0], 12_000, 2_400, 9_000, rng.range_i32(220, 420));
        } else {
            push(product_ids[0], 10_000, 2_000, 7_200, rng.range_i32(180, 320));
        }
        if i % 4 != 3 {
            if i % 3 == 0 {
                push(product_ids[1], 8_000, 1_200, 5_400, rng.range_i32(60, 110));
            } else {
                push(product_ids[1], 6_000, 1_000, 3_600, rng.range_i32(40, 85));
            }
        }
        if i % 3 != 2 {
            if i % 2 == 0 {
                push(product_ids[2], 10_000, 1_500, 7_200, rng.range_i32(110, 240));
            } else {
                push(product_ids[2], 8_000, 1_200, 5_400, rng.range_i32(60, 160));
            }
        }
    }
    let tank_ids: Vec<i64> = sqlx::query_scalar!(
        "INSERT INTO tanks (site_id, product_id, capacity_gal, safety_gal, target_drop_gal)
         SELECT * FROM UNNEST($1::int8[], $2::int8[], $3::int4[], $4::int4[], $5::int4[]) RETURNING id",
        &t_site,
        &t_prod,
        &t_cap,
        &t_safe,
        &t_target
    )
    .fetch_all(&mut *conn)
    .await?;
    let avg_profile: i32 = PROFILE.iter().sum::<i32>() / 24;
    let (mut r_tank, mut r_hour, mut r_rate) = (Vec::new(), Vec::new(), Vec::new());
    for (tid, base) in tank_ids.iter().zip(&t_base) {
        for (h, p) in PROFILE.iter().enumerate() {
            r_tank.push(*tid);
            r_hour.push(i16::try_from(h).unwrap_or(0));
            r_rate.push(base * p / avg_profile.max(1));
        }
    }
    sqlx::query!(
        "INSERT INTO tank_sales_rates (tank_id, hour_of_day, gal_per_hour)
         SELECT * FROM UNNEST($1::int8[], $2::int2[], $3::int4[])",
        &r_tank,
        &r_hour,
        &r_rate
    )
    .execute(&mut *conn)
    .await?;

    // Terminals, suppliers, contracts.
    let tc: Vec<String> = TERMINALS.iter().map(|t| t.0.to_string()).collect();
    let tn: Vec<String> = TERMINALS.iter().map(|t| t.1.to_string()).collect();
    let tci: Vec<String> = TERMINALS.iter().map(|t| t.2.to_string()).collect();
    let tla: Vec<f64> = TERMINALS.iter().map(|t| t.3).collect();
    let tlo: Vec<f64> = TERMINALS.iter().map(|t| t.4).collect();
    let terminal_ids: Vec<i64> = sqlx::query_scalar!(
        "INSERT INTO terminals (code, name, city, lat, lon)
         SELECT c, n, ci, la::numeric(9,6), lo::numeric(9,6)
         FROM UNNEST($1::text[], $2::text[], $3::text[], $4::float8[], $5::float8[]) AS u(c, n, ci, la, lo)
         RETURNING id",
        &tc,
        &tn,
        &tci,
        &tla,
        &tlo
    )
    .fetch_all(&mut *conn)
    .await?;
    let sn: Vec<String> = SUPPLIERS.iter().map(|s| s.to_string()).collect();
    let supplier_ids: Vec<i64> =
        sqlx::query_scalar!("INSERT INTO suppliers (name) SELECT * FROM UNNEST($1::text[]) RETURNING id", &sn)
            .fetch_all(&mut *conn)
            .await?;
    let period_start = start.date_naive().with_day(1).unwrap_or(start.date_naive());
    let period_end = last_day_of_next_month(start.date_naive());
    let (mut c_sup, mut c_term, mut c_prod, mut c_ps, mut c_pe, mut c_alloc) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (ti, sups) in TERMINAL_SUPPLIERS.iter().enumerate() {
        for &si in sups.iter() {
            for (pi, p) in PRODUCTS.iter().enumerate() {
                // Pinemark is the cheapest but tightly allocated at Brook (shows "allocation exhausted").
                let alloc = if si == 3 && ti == 0 { 6_000 } else { p.4 + rng.range_i32(-40, 40) * 1_000 };
                c_sup.push(supplier_ids[si]);
                c_term.push(terminal_ids[ti]);
                c_prod.push(product_ids[pi]);
                c_ps.push(period_start);
                c_pe.push(period_end);
                c_alloc.push(alloc);
            }
        }
    }
    sqlx::query!(
        "INSERT INTO contracts (supplier_id, terminal_id, product_id, period_start, period_end, allocation_gal)
         SELECT * FROM UNNEST($1::int8[], $2::int8[], $3::int8[], $4::date[], $5::date[], $6::int4[])",
        &c_sup,
        &c_term,
        &c_prod,
        &c_ps,
        &c_pe,
        &c_alloc
    )
    .execute(&mut *conn)
    .await?;

    // Trucks, compartments, drivers.
    let truck_codes: Vec<String> = TRUCKS.iter().map(|t| t.0.to_string()).collect();
    let truck_ids: Vec<i64> =
        sqlx::query_scalar!("INSERT INTO trucks (code) SELECT * FROM UNNEST($1::text[]) RETURNING id", &truck_codes)
            .fetch_all(&mut *conn)
            .await?;
    let (mut ct, mut cp, mut cc) = (Vec::new(), Vec::new(), Vec::new());
    for (tid, t) in truck_ids.iter().zip(TRUCKS.iter()) {
        for (i, cap) in t.1.iter().enumerate() {
            ct.push(*tid);
            cp.push(i16::try_from(i + 1).unwrap_or(1));
            cc.push(*cap);
        }
    }
    sqlx::query!(
        "INSERT INTO truck_compartments (truck_id, position, capacity_gal)
         SELECT * FROM UNNEST($1::int8[], $2::int2[], $3::int4[])",
        &ct,
        &cp,
        &cc
    )
    .execute(&mut *conn)
    .await?;
    let dn: Vec<String> = TRUCKS.iter().map(|t| t.2.to_string()).collect();
    sqlx::query!("INSERT INTO drivers (name) SELECT * FROM UNNEST($1::text[])", &dn)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Insert driver shifts for the plan day starting at `day` (template per truck). Skips days
/// that already have shifts.
pub async fn insert_shifts_for_day(conn: &mut PgConnection, day: NaiveDate) -> AppResult<i32> {
    let trucks = sqlx::query!("SELECT id, code FROM trucks ORDER BY code").fetch_all(&mut *conn).await?;
    let drivers = sqlx::query!("SELECT id, name FROM drivers ORDER BY id").fetch_all(&mut *conn).await?;
    let (mut st, mut sd, mut ss, mut se, mut sl) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for ((code, _, driver), tmpl) in TRUCKS.iter().zip(SHIFT_TEMPLATE.iter()) {
        let (Some((h, dur, limit)), Some(t), Some(d)) =
            (tmpl, trucks.iter().find(|t| t.code == *code), drivers.iter().find(|d| d.name == *driver))
        else {
            continue;
        };
        let starts = at_hour(day, *h);
        st.push(t.id);
        sd.push(d.id);
        ss.push(starts);
        se.push(starts + Duration::hours(*dur));
        sl.push(*limit);
    }
    let r = sqlx::query!(
        "INSERT INTO shifts (truck_id, driver_id, starts_at, ends_at, limit_minutes)
         SELECT * FROM UNNEST($1::int8[], $2::int8[], $3::timestamptz[], $4::timestamptz[], $5::int4[])
         ON CONFLICT DO NOTHING",
        &st,
        &sd,
        &ss,
        &se,
        &sl
    )
    .execute(&mut *conn)
    .await?;
    Ok(i32::try_from(r.rows_affected()).unwrap_or(0))
}

struct ContractMem {
    id: i64,
    terminal: TerminalRef,
    pos: LatLon,
    supplier: SupplierRef,
    product_id: i64,
    allocation: i32,
}

/// Regenerate all dynamic data from `seed`. Caller holds the transaction.
pub async fn reset(conn: &mut PgConnection, seed: i64, start: DateTime<Utc>, user_id: Option<i64>) -> AppResult<()> {
    sqlx::query!(
        "TRUNCATE load_events, load_compartments, load_drops, loads, tank_readings, rack_prices, shifts RESTART IDENTITY"
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!("ALTER SEQUENCE load_number_seq RESTART WITH 1001").execute(&mut *conn).await?;
    sqlx::query!(
        "INSERT INTO sim_clock (id, now_at, seed, step_count, last_step) VALUES (1, $1, $2, 0, NULL)
         ON CONFLICT (id) DO UPDATE SET now_at = $1, seed = $2, step_count = 0, last_step = NULL, updated_at = now()",
        start,
        seed
    )
    .execute(&mut *conn)
    .await?;
    let s = settings(conn).await?;
    let (window_from, _) = plan_window(start, s.plan_window_start_hour_utc);
    let today = window_from.date_naive();
    insert_shifts_for_day(conn, today - Duration::days(1)).await?;
    insert_shifts_for_day(conn, today).await?;

    let mut rng = Rng::new(seed);

    // ---- rack prices: 7 days of history + today per contract source.
    let contracts: Vec<ContractMem> = sqlx::query!(
        r#"SELECT c.id, c.product_id, c.allocation_gal, t.id AS tid, t.code, t.name AS tname, t.city,
                  t.lat::float8 AS "lat!", t.lon::float8 AS "lon!", su.id AS sid, su.name AS sname
           FROM contracts c JOIN terminals t ON t.id = c.terminal_id JOIN suppliers su ON su.id = c.supplier_id
           ORDER BY c.id"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| ContractMem {
        id: r.id,
        terminal: TerminalRef { id: r.tid, code: r.code, name: r.tname, city: r.city },
        pos: LatLon { lat: r.lat, lon: r.lon },
        supplier: SupplierRef { id: r.sid, name: r.sname },
        product_id: r.product_id,
        allocation: r.allocation_gal,
    })
    .collect();
    let product_rows = sqlx::query!("SELECT id, code, tax_micros_per_gal FROM products ORDER BY id")
        .fetch_all(&mut *conn)
        .await?;
    let sim_today = start.date_naive();
    let mut prices: BTreeMap<(i64, NaiveDate), i64> = BTreeMap::new(); // (contract id, date) -> micros
    let (mut p_t, mut p_s, mut p_p, mut p_d, mut p_m) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for c in &contracts {
        let pi = product_rows.iter().position(|p| p.id == c.product_id).unwrap_or(0);
        let ti = TERMINALS.iter().position(|t| t.0 == c.terminal.code).unwrap_or(0);
        let si = SUPPLIERS.iter().position(|n| *n == c.supplier.name).unwrap_or(0);
        let mut price = PRODUCTS[pi].3 + TERMINAL_OFFSET[ti] + SUPPLIER_OFFSET[si] + rng.range(-100, 100) * 100;
        for back in (0..=7).rev() {
            let d = sim_today - Duration::days(back);
            if back < 7 {
                price = price_walk(price, seed, i64::from(d.num_days_from_ce()), c.id);
            }
            prices.insert((c.id, d), price);
            p_t.push(c.terminal.id);
            p_s.push(c.supplier.id);
            p_p.push(c.product_id);
            p_d.push(d);
            p_m.push(price);
        }
    }
    sqlx::query!(
        "INSERT INTO rack_prices (terminal_id, supplier_id, product_id, price_date, price_micros, updated_at)
         SELECT t, s, p, d, m, d::timestamptz + interval '4 hours'
         FROM UNNEST($1::int8[], $2::int8[], $3::int8[], $4::date[], $5::int8[]) AS u(t, s, p, d, m)",
        &p_t,
        &p_s,
        &p_p,
        &p_d,
        &p_m
    )
    .execute(&mut *conn)
    .await?;

    // ---- readings: choose today's level, then walk 48 h backwards adding draw (with refills).
    let tank_list = tanks(conn).await?;
    let rate_map = rates(conn).await?;
    let (mut r_t, mut r_at, mut r_g) = (Vec::new(), Vec::new(), Vec::new());
    let mut refills: Vec<(i64, DateTime<Utc>, i32)> = Vec::new(); // (tank, time, gallons)
    for t in &tank_list {
        let rates = rate_map.get(&t.tank_id).copied().unwrap_or([0; 24]);
        let avg = (rates.iter().sum::<i32>() / 24).max(1);
        let p = t.params;
        // Urgency mix by hours of stock at the average rate: ~8 % red, ~17 % watch, rest healthy.
        let cat = rng.range(0, 99);
        let hours = if cat < 8 {
            rng.range_i32(3, 10)
        } else if cat < 25 {
            rng.range_i32(14, 22)
        } else {
            rng.range_i32(27, (p.capacity_gal / avg).max(28))
        };
        let level_now = (hours * avg)
        .clamp(150, p.capacity_gal - 100);
        let mut lvl = level_now;
        r_t.push(t.tank_id);
        r_at.push(start);
        r_g.push(lvl);
        for k in 1..=48i64 {
            let at = start - Duration::hours(k);
            let hour = usize::try_from(chrono::Timelike::hour(&at)).unwrap_or(0);
            let noise = range_from(keyed(seed, -k, t.tank_id), 850, 1150);
            let draw = i32::try_from(i64::from(rates[hour]) * noise / 1000).unwrap_or(0);
            let mut prev = lvl + draw;
            if prev > p.capacity_gal - 150 {
                prev -= p.target_drop_gal;
                refills.push((t.tank_id, at + Duration::minutes(30), p.target_drop_gal));
            }
            lvl = prev.clamp(0, p.capacity_gal);
            r_t.push(t.tank_id);
            r_at.push(at);
            r_g.push(lvl);
        }
    }
    let src = vec!["seed".to_string(); r_t.len()];
    sqlx::query!(
        "INSERT INTO tank_readings (tank_id, read_at, gallons, source)
         SELECT * FROM UNNEST($1::int8[], $2::timestamptz[], $3::int4[], $4::text[])",
        &r_t,
        &r_at,
        &r_g,
        &src
    )
    .execute(&mut *conn)
    .await?;

    // ---- delivered history: a few of the refills in the last ~30 h become delivered loads.
    let trucks = sqlx::query!("SELECT id, code FROM trucks ORDER BY code").fetch_all(&mut *conn).await?;
    let mut busy: Vec<(i64, DateTime<Utc>, DateTime<Utc>)> = Vec::new();
    let mut delivered: Vec<NewLoad> = Vec::new();
    refills.sort_by_key(|r| (r.1, r.0));
    for (tank_id, at, gallons) in refills.iter().copied() {
        if delivered.len() >= 5 || at < start - Duration::hours(30) || at > start - Duration::hours(2) {
            continue;
        }
        let Some(t) = tank_list.iter().find(|t| t.tank_id == tank_id) else { continue };
        let Some(prod) = product_rows.iter().find(|p| p.id == t.product.id) else { continue };
        let day = at.date_naive();
        let cands: Vec<Candidate> = contracts
            .iter()
            .filter(|c| c.product_id == t.product.id)
            .map(|c| {
                let (why, freight) = route_freight(c.pos, &[t.pos], &s);
                Candidate {
                    terminal: c.terminal.clone(),
                    supplier: c.supplier.clone(),
                    contract_id: c.id,
                    price: prices.get(&(c.id, day)).map(|m| PriceInfo { id: 0, micros: *m, is_today: true }),
                    allocation_gal: c.allocation,
                    used_gal: 0,
                    freight: why,
                    freight_micros: freight,
                }
            })
            .collect();
        let Some(best) = rank(cands, prod.tax_micros_per_gal, gallons).into_iter().find(|o| o.rankable) else { continue };
        let Some(cm) = contracts.iter().find(|c| c.id == best.contract_id) else { continue };
        let probe = plan_trip(at, cm.pos, &[Stop { site_id: t.site.id, pos: t.pos }], &s);
        let lead = probe.arrivals.first().map_or(Duration::zero(), |a| *a - at);
        let raw_start = at - lead;
        let snap_secs = i64::from(SNAP_MINUTES) * 60;
        let start_at = DateTime::from_timestamp(raw_start.timestamp().div_euclid(snap_secs) * snap_secs, 0).unwrap_or(raw_start);
        let trip = plan_trip(start_at, cm.pos, &[Stop { site_id: t.site.id, pos: t.pos }], &s);
        let Some(truck) = trucks.iter().take(4).find(|tr| {
            !busy.iter().any(|(id, a, b)| *id == tr.id && *a < trip.end_at && start_at < *b)
        }) else {
            continue;
        };
        busy.push((truck.id, start_at, trip.end_at));
        let arrival = trip.arrivals.first().copied().unwrap_or(trip.end_at);
        delivered.push(NewLoad {
            status: LoadStatus::Delivered,
            product_id: t.product.id,
            terminal_id: cm.terminal.id,
            supplier_id: cm.supplier.id,
            contract_id: Some(cm.id),
            truck_id: Some(truck.id),
            start_at: Some(start_at),
            end_at: Some(trip.end_at),
            rack: best.rack_micros,
            freight: best.freight_micros,
            tax: best.tax_micros,
            check_status: Some(Severity::Green),
            created_by: user_id,
            created_at: start_at - Duration::hours(3),
            drops: vec![NewDrop { seq: 1, site_id: t.site.id, tank_id, compartments: split_standard(gallons, 1) }],
            events: vec![
                NewEvent { from: None, to: LoadStatus::Planned, at: start_at - Duration::hours(3), user_id },
                NewEvent { from: Some(LoadStatus::Planned), to: LoadStatus::Dispatched, at: start_at, user_id },
                NewEvent {
                    from: Some(LoadStatus::Dispatched),
                    to: LoadStatus::Loaded,
                    at: start_at + Duration::minutes(i64::from(s.load_minutes)),
                    user_id,
                },
                NewEvent {
                    from: Some(LoadStatus::Loaded),
                    to: LoadStatus::Delivered,
                    at: arrival + Duration::minutes(i64::from(s.unload_minutes)),
                    user_id: None,
                },
            ],
        });
    }
    insert_loads(conn, &delivered).await?;

    // ---- today's work, through the same flows the API uses.
    seed_current_loads(conn, &s, user_id).await
}

async fn seed_current_loads(conn: &mut PgConnection, s: &PlanSettings, user_id: Option<i64>) -> AppResult<()> {
    let clk = clock(conn).await?;
    let snap = Snapshot::load(conn, s, DeliveryScope::IN_FLIGHT).await?;
    let proj = snap.project_all(clk.now);
    let mut needy: Vec<(i32, i64, i64, i64)> = snap
        .tanks
        .iter()
        .filter_map(|t| {
            let p = proj.get(&t.tank_id)?;
            (p.window.open_now || p.gallons_now < t.params.safety_gal)
                .then(|| (p.minutes_to_safety().unwrap_or(i32::MAX), t.tank_id, t.site.id, t.product.id))
        })
        .collect();
    needy.sort();
    let trucks = sqlx::query!("SELECT id, code FROM trucks ORDER BY code").fetch_all(&mut *conn).await?;
    let truck = |code: &str| trucks.iter().find(|t| t.code == code).map(|t| t.id);
    // (truck code, start offset minutes, advance to): None truck = leave in the tray.
    let plan: [(Option<&str>, i64, Option<LoadStatus>); 5] = [
        (Some("T-01"), 0, Some(LoadStatus::Loaded)),
        (Some("T-02"), 60, None),
        (Some("T-04"), 165, None),
        (None, 0, None),
        (None, 0, None),
    ];
    for ((_, _, site_id, product_id), (tcode, offset, advance)) in needy.iter().zip(plan.iter()) {
        let spec = CreateSpec { product_id: *product_id, source: None, drops: vec![DropSpec { site_id: *site_id, compartments: None }] };
        let id = match create_load(conn, &clk, s, user_id, spec).await {
            Ok(id) => id,
            Err(e) => {
                tracing::warn!(error = %e, site_id, "seed: could not create load");
                continue;
            }
        };
        let Some(truck_id) = tcode.and_then(truck) else { continue };
        let patch = crate::model::LoadPatch {
            version: 1,
            truck_id: Some(Some(truck_id)),
            start_at: Some(Some(clk.now + Duration::minutes(*offset))),
            terminal_id: None,
            supplier_id: None,
            drops: None,
        };
        if let Err(e) = update_load(conn, &clk, s, id, patch).await {
            tracing::warn!(error = %e, id, "seed: could not place load");
            continue;
        }
        if let Some(LoadStatus::Loaded) = advance {
            advance_load(conn, &clk, s, user_id, id, LoadStatus::Dispatched, 2).await?;
            advance_load(conn, &clk, s, user_id, id, LoadStatus::Loaded, 3).await?;
        }
    }
    Ok(())
}
