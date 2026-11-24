//! Inventory snapshot: tanks, latest readings, sales rates and scheduled deliveries, loaded
//! once per request and projected with `domain::projection`.

use chrono::{DateTime, Duration, Utc};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap};

use super::reference::{tanks, TankInfo};
use crate::domain::geo::LatLon;
use crate::domain::projection::{project, Delivery, Rates, TankProjection};
use crate::domain::trip::{plan_trip, Stop};
use crate::domain::PlanSettings;
use crate::error::AppResult;

pub struct Snapshot {
    pub tanks: Vec<TankInfo>,
    pub latest: HashMap<i64, (DateTime<Utc>, i32)>,
    pub rates: HashMap<i64, Rates>,
    pub deliveries: HashMap<i64, Vec<Delivery>>,
}

/// Which loads count as scheduled deliveries in a projection.
#[derive(Debug, Clone, Copy)]
pub struct DeliveryScope {
    /// Include assigned planned loads (evaluate's "what if"); inventory uses in-flight only.
    pub include_planned: bool,
    pub exclude_load: Option<i64>,
}

impl DeliveryScope {
    pub const IN_FLIGHT: DeliveryScope = DeliveryScope { include_planned: false, exclude_load: None };
}

pub async fn latest_readings(conn: &mut PgConnection) -> AppResult<HashMap<i64, (DateTime<Utc>, i32)>> {
    let rows = sqlx::query!(
        "SELECT DISTINCT ON (tank_id) tank_id, read_at, gallons FROM tank_readings ORDER BY tank_id, read_at DESC"
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.tank_id, (r.read_at, r.gallons))).collect())
}

pub async fn rates(conn: &mut PgConnection) -> AppResult<HashMap<i64, Rates>> {
    let rows = sqlx::query!("SELECT tank_id, hour_of_day, gal_per_hour FROM tank_sales_rates")
        .fetch_all(&mut *conn)
        .await?;
    let mut out: HashMap<i64, Rates> = HashMap::new();
    for r in rows {
        let h = usize::try_from(r.hour_of_day).unwrap_or(0) % 24;
        out.entry(r.tank_id).or_insert([0; 24])[h] = r.gal_per_hour;
    }
    Ok(out)
}

/// (tank_id, gallons) delivered at one stop.
pub type TankGallons = Vec<(i64, i32)>;

/// A scheduled (not yet delivered) load with its route, for arrival computation.
#[derive(Debug, Clone)]
pub struct ScheduledLoad {
    pub load_id: i64,
    pub status: String,
    pub start_at: DateTime<Utc>,
    pub terminal_pos: LatLon,
    /// (site_id, pos, [(tank_id, gallons)]) in visit order.
    pub drops: Vec<(i64, LatLon, TankGallons)>,
}

impl ScheduledLoad {
    pub fn arrivals(&self, s: &PlanSettings) -> Vec<DateTime<Utc>> {
        let stops: Vec<Stop> = self.drops.iter().map(|d| Stop { site_id: d.0, pos: d.1 }).collect();
        plan_trip(self.start_at, self.terminal_pos, &stops, s).arrivals
    }
}

pub async fn scheduled_loads(conn: &mut PgConnection, scope: DeliveryScope) -> AppResult<Vec<ScheduledLoad>> {
    let rows = sqlx::query!(
        r#"SELECT l.id, l.status, l.start_at AS "start_at!",
                  t.lat::float8 AS "tlat!", t.lon::float8 AS "tlon!",
                  d.seq, d.site_id, s.lat::float8 AS "slat!", s.lon::float8 AS "slon!",
                  c.tank_id, SUM(c.gallons)::int4 AS "gallons!"
           FROM loads l
           JOIN terminals t ON t.id = l.terminal_id
           JOIN load_drops d ON d.load_id = l.id
           JOIN sites s ON s.id = d.site_id
           JOIN load_compartments c ON c.drop_id = d.id
           WHERE l.start_at IS NOT NULL
             AND (l.status IN ('dispatched', 'loaded') OR ($1 AND l.status = 'planned'))
             AND l.id <> $2
           GROUP BY l.id, l.status, l.start_at, t.lat, t.lon, d.seq, d.site_id, s.lat, s.lon, c.tank_id
           ORDER BY l.id, d.seq"#,
        scope.include_planned,
        scope.exclude_load.unwrap_or(0)
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out: Vec<ScheduledLoad> = Vec::new();
    for r in rows {
        if out.last().map(|l| l.load_id) != Some(r.id) {
            out.push(ScheduledLoad {
                load_id: r.id,
                status: r.status.clone(),
                start_at: r.start_at,
                terminal_pos: LatLon { lat: r.tlat, lon: r.tlon },
                drops: Vec::new(),
            });
        }
        if let Some(l) = out.last_mut() {
            match l.drops.last_mut() {
                Some(d) if d.0 == r.site_id => d.2.push((r.tank_id, r.gallons)),
                _ => l.drops.push((r.site_id, LatLon { lat: r.slat, lon: r.slon }, vec![(r.tank_id, r.gallons)])),
            }
        }
    }
    Ok(out)
}

pub fn deliveries_from(loads: &[ScheduledLoad], s: &PlanSettings) -> HashMap<i64, Vec<Delivery>> {
    let mut out: HashMap<i64, Vec<Delivery>> = HashMap::new();
    for l in loads {
        for (arrival, d) in l.arrivals(s).into_iter().zip(&l.drops) {
            for (tank, gal) in &d.2 {
                out.entry(*tank).or_default().push(Delivery { at: arrival, gallons: *gal });
            }
        }
    }
    out
}

impl Snapshot {
    pub async fn load(conn: &mut PgConnection, s: &PlanSettings, scope: DeliveryScope) -> AppResult<Snapshot> {
        let tanks = tanks(conn).await?;
        let latest = latest_readings(conn).await?;
        let rates = rates(conn).await?;
        let loads = scheduled_loads(conn, scope).await?;
        Ok(Snapshot { tanks, latest, rates, deliveries: deliveries_from(&loads, s) })
    }

    pub fn tank(&self, id: i64) -> Option<&TankInfo> {
        self.tanks.iter().find(|t| t.tank_id == id)
    }

    pub fn tank_at(&self, site_id: i64, product_id: i64) -> Option<&TankInfo> {
        self.tanks.iter().find(|t| t.site.id == site_id && t.product.id == product_id)
    }

    /// Projection at `now`; None if the tank has no reading.
    pub fn project(&self, tank_id: i64, now: DateTime<Utc>, extend: Option<DateTime<Utc>>) -> Option<TankProjection> {
        let t = self.tank(tank_id)?;
        let (at, gal) = *self.latest.get(&tank_id)?;
        let rates = self.rates.get(&tank_id).copied().unwrap_or([0; 24]);
        let none = Vec::new();
        let d = self.deliveries.get(&tank_id).unwrap_or(&none);
        Some(project(t.params, at, gal, &rates, d, now, extend))
    }

    pub fn project_all(&self, now: DateTime<Utc>) -> HashMap<i64, TankProjection> {
        self.tanks
            .iter()
            .filter_map(|t| self.project(t.tank_id, now, None).map(|p| (t.tank_id, p)))
            .collect()
    }
}

/// Readings in (now - hours, now] per tank, oldest first.
pub async fn readings_since(
    conn: &mut PgConnection,
    now: DateTime<Utc>,
    hours: i64,
    site_id: Option<i64>,
) -> AppResult<BTreeMap<i64, Vec<(DateTime<Utc>, i32)>>> {
    let from = now - Duration::hours(hours);
    let rows = sqlx::query!(
        "SELECT r.tank_id, r.read_at, r.gallons FROM tank_readings r JOIN tanks t ON t.id = r.tank_id
         WHERE r.read_at > $1 AND r.read_at <= $2 AND ($3::int8 IS NULL OR t.site_id = $3)
         ORDER BY r.tank_id, r.read_at",
        from,
        now,
        site_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out: BTreeMap<i64, Vec<(DateTime<Utc>, i32)>> = BTreeMap::new();
    for r in rows {
        out.entry(r.tank_id).or_default().push((r.read_at, r.gallons));
    }
    Ok(out)
}
