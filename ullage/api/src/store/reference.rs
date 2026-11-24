//! Read-mostly reference data (products, sites + tanks, terminals + contracts, trucks + shifts).

use chrono::{DateTime, NaiveDate, Utc};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap};

use super::product_ref;
use crate::domain::geo::LatLon;
use crate::domain::projection::TankParams;
use crate::domain::PlanSettings;
use crate::error::AppResult;
use crate::model::{
    Compartment, Contract, Product, ProductRef, Shift, Site, SiteRef, SupplierRef, Tank, Terminal, TerminalRef,
    Truck,
};

pub async fn products(conn: &mut PgConnection) -> AppResult<Vec<Product>> {
    let rows = sqlx::query!("SELECT id, code, name, tax_micros_per_gal FROM products ORDER BY id")
        .fetch_all(&mut *conn)
        .await?;
    rows.into_iter()
        .map(|r| {
            let p = product_ref(r.id, &r.code, r.name)?;
            Ok(Product { id: p.id, code: p.code, name: p.name, tax_micros_per_gal: r.tax_micros_per_gal })
        })
        .collect()
}

pub async fn product(conn: &mut PgConnection, id: i64) -> AppResult<Option<Product>> {
    Ok(products(conn).await?.into_iter().find(|p| p.id == id))
}

pub async fn sites(conn: &mut PgConnection) -> AppResult<Vec<Site>> {
    let sites = sqlx::query!(
        r#"SELECT id, code, name, city, lat::float8 AS "lat!", lon::float8 AS "lon!" FROM sites ORDER BY name, id"#
    )
    .fetch_all(&mut *conn)
    .await?;
    let tanks = sqlx::query!(
        "SELECT id, site_id, product_id, capacity_gal, safety_gal, target_drop_gal FROM tanks ORDER BY site_id, product_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut by_site: HashMap<i64, Vec<Tank>> = HashMap::new();
    for t in tanks {
        by_site.entry(t.site_id).or_default().push(Tank {
            id: t.id,
            product_id: t.product_id,
            capacity_gal: t.capacity_gal,
            safety_gal: t.safety_gal,
            target_drop_gal: t.target_drop_gal,
        });
    }
    Ok(sites
        .into_iter()
        .map(|s| Site {
            tanks: by_site.remove(&s.id).unwrap_or_default(),
            id: s.id,
            code: s.code,
            name: s.name,
            city: s.city,
            lat: s.lat,
            lon: s.lon,
        })
        .collect())
}

#[derive(Debug, Clone)]
pub struct SiteGeo {
    pub site: SiteRef,
    pub pos: LatLon,
}

pub async fn site_geo(conn: &mut PgConnection, id: i64) -> AppResult<Option<SiteGeo>> {
    let r = sqlx::query!(
        r#"SELECT id, code, name, city, lat::float8 AS "lat!", lon::float8 AS "lon!" FROM sites WHERE id = $1"#,
        id
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(r.map(|r| SiteGeo {
        site: SiteRef { id: r.id, code: r.code, name: r.name, city: r.city },
        pos: LatLon { lat: r.lat, lon: r.lon },
    }))
}

/// A tank with everything the projection and evaluation need.
#[derive(Debug, Clone)]
pub struct TankInfo {
    pub tank_id: i64,
    pub site: SiteRef,
    pub pos: LatLon,
    pub product: ProductRef,
    pub params: TankParams,
}

pub async fn tanks(conn: &mut PgConnection) -> AppResult<Vec<TankInfo>> {
    let rows = sqlx::query!(
        r#"SELECT t.id, t.site_id, s.code AS site_code, s.name AS site_name, s.city,
                  s.lat::float8 AS "lat!", s.lon::float8 AS "lon!",
                  t.product_id, p.code AS product_code, p.name AS product_name,
                  t.capacity_gal, t.safety_gal, t.target_drop_gal
           FROM tanks t JOIN sites s ON s.id = t.site_id JOIN products p ON p.id = t.product_id
           ORDER BY s.name, t.product_id"#
    )
    .fetch_all(&mut *conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(TankInfo {
                tank_id: r.id,
                site: SiteRef { id: r.site_id, code: r.site_code, name: r.site_name, city: r.city },
                pos: LatLon { lat: r.lat, lon: r.lon },
                product: product_ref(r.product_id, &r.product_code, r.product_name)?,
                params: TankParams {
                    capacity_gal: r.capacity_gal,
                    safety_gal: r.safety_gal,
                    target_drop_gal: r.target_drop_gal,
                },
            })
        })
        .collect()
}

pub async fn terminals(conn: &mut PgConnection) -> AppResult<Vec<Terminal>> {
    let ts = sqlx::query!(
        r#"SELECT id, code, name, city, lat::float8 AS "lat!", lon::float8 AS "lon!" FROM terminals ORDER BY code"#
    )
    .fetch_all(&mut *conn)
    .await?;
    let cs = sqlx::query!(
        r#"SELECT c.id, c.terminal_id, c.supplier_id, su.name AS supplier_name, c.product_id,
                  c.period_start, c.period_end, c.allocation_gal,
                  (c.allocation_gal - COALESCE((SELECT SUM(l.gallons) FROM loads l WHERE l.contract_id = c.id), 0))::int8
                      AS "remaining!"
           FROM contracts c JOIN suppliers su ON su.id = c.supplier_id
           ORDER BY c.terminal_id, su.name, c.product_id, c.period_start"#
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut by_t: HashMap<i64, Vec<Contract>> = HashMap::new();
    for c in cs {
        by_t.entry(c.terminal_id).or_default().push(Contract {
            id: c.id,
            supplier: SupplierRef { id: c.supplier_id, name: c.supplier_name },
            product_id: c.product_id,
            period_start: c.period_start,
            period_end: c.period_end,
            allocation_gal: c.allocation_gal,
            allocation_remaining_gal: c.remaining,
        });
    }
    Ok(ts
        .into_iter()
        .map(|t| Terminal {
            contracts: by_t.remove(&t.id).unwrap_or_default(),
            id: t.id,
            code: t.code,
            name: t.name,
            city: t.city,
            lat: t.lat,
            lon: t.lon,
        })
        .collect())
}

#[derive(Debug, Clone)]
pub struct TerminalGeo {
    pub terminal: TerminalRef,
    pub pos: LatLon,
}

pub async fn terminal_geo(conn: &mut PgConnection, id: i64) -> AppResult<Option<TerminalGeo>> {
    let r = sqlx::query!(
        r#"SELECT id, code, name, city, lat::float8 AS "lat!", lon::float8 AS "lon!" FROM terminals WHERE id = $1"#,
        id
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(r.map(|r| TerminalGeo {
        terminal: TerminalRef { id: r.id, code: r.code, name: r.name, city: r.city },
        pos: LatLon { lat: r.lat, lon: r.lon },
    }))
}

pub async fn supplier(conn: &mut PgConnection, id: i64) -> AppResult<Option<SupplierRef>> {
    let r = sqlx::query!("SELECT id, name FROM suppliers WHERE id = $1", id)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(r.map(|r| SupplierRef { id: r.id, name: r.name }))
}

#[derive(Debug, Clone)]
pub struct TruckInfo {
    pub id: i64,
    pub code: String,
    pub compartments: Vec<Compartment>,
}

impl TruckInfo {
    pub fn capacity_gal(&self) -> i32 {
        self.compartments.iter().map(|c| c.capacity_gal).sum()
    }
    pub fn pairs(&self) -> Vec<(i16, i32)> {
        self.compartments.iter().map(|c| (c.position, c.capacity_gal)).collect()
    }
}

/// All trucks ordered by code, with compartments in position order.
pub async fn trucks_info(conn: &mut PgConnection) -> AppResult<Vec<TruckInfo>> {
    let ts = sqlx::query!("SELECT id, code FROM trucks ORDER BY code").fetch_all(&mut *conn).await?;
    let cs = sqlx::query!("SELECT truck_id, position, capacity_gal FROM truck_compartments ORDER BY truck_id, position")
        .fetch_all(&mut *conn)
        .await?;
    let mut by: BTreeMap<i64, Vec<Compartment>> = BTreeMap::new();
    for c in cs {
        by.entry(c.truck_id).or_default().push(Compartment { position: c.position, capacity_gal: c.capacity_gal });
    }
    Ok(ts
        .into_iter()
        .map(|t| TruckInfo { compartments: by.remove(&t.id).unwrap_or_default(), id: t.id, code: t.code })
        .collect())
}

/// Shifts overlapping [from, to), first per truck by start.
pub async fn shifts_in(
    conn: &mut PgConnection,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    s: &PlanSettings,
) -> AppResult<HashMap<i64, Shift>> {
    let rows = sqlx::query!(
        r#"SELECT sh.id, sh.truck_id, d.name AS driver_name, sh.starts_at, sh.ends_at, sh.limit_minutes
           FROM shifts sh JOIN drivers d ON d.id = sh.driver_id
           WHERE sh.starts_at < $2 AND sh.ends_at > $1
           ORDER BY sh.truck_id, sh.starts_at"#,
        from,
        to
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out = HashMap::new();
    for r in rows {
        out.entry(r.truck_id).or_insert(Shift {
            id: r.id,
            driver_name: r.driver_name,
            starts_at: r.starts_at,
            ends_at: r.ends_at,
            limit_minutes: r.limit_minutes,
            legal_max_minutes: s.legal_max_duty_minutes,
        });
    }
    Ok(out)
}

pub async fn trucks(
    conn: &mut PgConnection,
    window: (DateTime<Utc>, DateTime<Utc>),
    s: &PlanSettings,
) -> AppResult<Vec<Truck>> {
    let infos = trucks_info(conn).await?;
    let mut shifts = shifts_in(conn, window.0, window.1, s).await?;
    Ok(infos
        .into_iter()
        .map(|t| Truck {
            capacity_gal: t.capacity_gal(),
            shift: shifts.remove(&t.id),
            id: t.id,
            code: t.code,
            compartments: t.compartments,
        })
        .collect())
}

/// Contract valid on `day` for (terminal, supplier, product), with allocation remaining
/// excluding `exclude_load`.
pub async fn contract_for(
    conn: &mut PgConnection,
    terminal_id: i64,
    supplier_id: i64,
    product_id: i64,
    day: NaiveDate,
    exclude_load: Option<i64>,
) -> AppResult<Option<(i64, i64)>> {
    let r = sqlx::query!(
        r#"SELECT c.id,
                  (c.allocation_gal - COALESCE((SELECT SUM(l.gallons) FROM loads l
                                                WHERE l.contract_id = c.id AND l.id <> $5), 0))::int8 AS "remaining!"
           FROM contracts c
           WHERE c.terminal_id = $1 AND c.supplier_id = $2 AND c.product_id = $3
             AND $4 BETWEEN c.period_start AND c.period_end"#,
        terminal_id,
        supplier_id,
        product_id,
        day,
        exclude_load.unwrap_or(0)
    )
    .fetch_optional(&mut *conn)
    .await?;
    Ok(r.map(|r| (r.id, r.remaining)))
}
