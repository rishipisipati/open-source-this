//! Loads: persistence (bulk inserts), validation of drop specs, pricing, evaluation over DB
//! state, and the create / patch / advance / suggest flows.

use chrono::{DateTime, Duration, Utc};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap, HashSet};

use super::buying::{candidates, price_for, rank_for};
use super::inventory::{DeliveryScope, Snapshot};
use super::reference::{contract_for, supplier, terminal_geo, trucks_info, TerminalGeo};
use super::{product_ref, Clock};
use crate::domain::buy::{best_landed, PriceInfo};
use crate::domain::evaluate::{evaluate, DropCtx, EvalInput, LandedCtx, OtherLoad, ShiftCtx};
use crate::domain::geo::{route_freight, LatLon};
use crate::domain::money::breakdown;
use crate::domain::projection::{TankParams, TankProjection};
use crate::domain::split::{split_standard, STANDARD_COMPARTMENT_GAL};
use crate::domain::suggest::{group, Needy};
use crate::domain::trip::Trip;
use crate::domain::{is_snapped, PlanSettings};
use crate::error::{AppError, AppResult, FieldErrors};
use crate::model::{
    Evaluation, FreightWhy, IssueCode, Load, LoadCompartment, LoadDetail, LoadDrop, LoadEvent, LoadPatch, LoadStatus,
    Product, Severity, SiteRef, StatusCounts, SupplierRef, TerminalRef,
};

/// Standard truck volume used when pairing suggested drops.
pub const STANDARD_TRUCK_GAL: i32 = 5 * STANDARD_COMPARTMENT_GAL;
/// Max straight-line distance between two sites grouped into one suggested load.
pub const MAX_PAIR_M: i64 = 40_000;

// ------------------------------------------------------------------ reading loads

#[derive(Debug, Clone)]
pub struct LoadRec {
    pub load: Load,
    pub contract_id: Option<i64>,
    pub rack: i64,
    pub freight: i64,
    pub tax: i64,
    /// Tank per drop, in seq order.
    pub tank_ids: Vec<i64>,
}

impl LoadRec {
    pub fn drop_specs(&self) -> Vec<DropSpec> {
        self.load
            .drops
            .iter()
            .map(|d| DropSpec {
                site_id: d.site.id,
                compartments: Some(
                    self.load
                        .compartments
                        .iter()
                        .filter(|c| c.site_id == d.site.id)
                        .map(|c| (i64::from(c.position), i64::from(c.gallons)))
                        .collect(),
                ),
            })
            .collect()
    }
}

pub fn code(number: i32) -> String {
    format!("L-{number}")
}

/// Fetch loads by id; output follows the order of `ids` (missing ids are skipped).
pub async fn fetch(conn: &mut PgConnection, ids: &[i64]) -> AppResult<Vec<LoadRec>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query!(
        r#"SELECT l.id, l.number, l.status, l.version, l.product_id, p.code AS pcode, p.name AS pname,
                  l.terminal_id, t.code AS tcode, t.name AS tname, t.city AS tcity,
                  l.supplier_id, su.name AS sname, l.contract_id, l.truck_id, l.start_at, l.end_at,
                  l.gallons, l.rack_micros, l.freight_micros, l.tax_micros, l.landed_micros, l.total_cents,
                  l.check_status
           FROM loads l
           JOIN products p ON p.id = l.product_id
           JOIN terminals t ON t.id = l.terminal_id
           JOIN suppliers su ON su.id = l.supplier_id
           WHERE l.id = ANY($1)"#,
        ids
    )
    .fetch_all(&mut *conn)
    .await?;
    let parts = sqlx::query!(
        r#"SELECT d.load_id, d.seq, d.site_id, s.code, s.name, s.city, c.position, c.tank_id, c.gallons
           FROM load_drops d
           JOIN sites s ON s.id = d.site_id
           JOIN load_compartments c ON c.drop_id = d.id
           WHERE d.load_id = ANY($1)
           ORDER BY d.load_id, d.seq, c.position"#,
        ids
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut drops: HashMap<i64, Vec<LoadDrop>> = HashMap::new();
    let mut comps: HashMap<i64, Vec<LoadCompartment>> = HashMap::new();
    let mut tanks: HashMap<i64, Vec<i64>> = HashMap::new();
    for p in parts {
        let ds = drops.entry(p.load_id).or_default();
        match ds.last_mut() {
            Some(d) if d.seq == p.seq => d.gallons += p.gallons,
            _ => {
                ds.push(LoadDrop {
                    seq: p.seq,
                    site: SiteRef { id: p.site_id, code: p.code, name: p.name, city: p.city },
                    tank_id: p.tank_id,
                    gallons: p.gallons,
                });
                tanks.entry(p.load_id).or_default().push(p.tank_id);
            }
        }
        comps.entry(p.load_id).or_default().push(LoadCompartment {
            position: p.position,
            site_id: p.site_id,
            gallons: p.gallons,
        });
    }
    let mut by_id: HashMap<i64, LoadRec> = HashMap::new();
    for r in rows {
        let status = LoadStatus::parse(&r.status).ok_or_else(|| AppError::Internal(format!("bad status {}", r.status)))?;
        let mut cs = comps.remove(&r.id).unwrap_or_default();
        cs.sort_by_key(|c| c.position);
        by_id.insert(
            r.id,
            LoadRec {
                load: Load {
                    id: r.id,
                    code: code(r.number),
                    status,
                    version: r.version,
                    product: product_ref(r.product_id, &r.pcode, r.pname)?,
                    terminal: TerminalRef { id: r.terminal_id, code: r.tcode, name: r.tname, city: r.tcity },
                    supplier: SupplierRef { id: r.supplier_id, name: r.sname },
                    truck_id: r.truck_id,
                    start_at: r.start_at,
                    end_at: r.end_at,
                    gallons: r.gallons,
                    drops: drops.remove(&r.id).unwrap_or_default(),
                    compartments: cs,
                    landed_micros: r.landed_micros,
                    total_cents: r.total_cents,
                    check_status: r.check_status.as_deref().and_then(Severity::parse),
                    earliest_runout_at: None,
                },
                contract_id: r.contract_id,
                rack: r.rack_micros,
                freight: r.freight_micros,
                tax: r.tax_micros,
                tank_ids: tanks.remove(&r.id).unwrap_or_default(),
            },
        );
    }
    Ok(ids.iter().filter_map(|id| by_id.remove(id)).collect())
}

/// Fill `earliest_runout_at` from inventory projections.
pub fn attach_runouts(recs: &mut [LoadRec], proj: &HashMap<i64, TankProjection>) {
    for r in recs.iter_mut() {
        r.load.earliest_runout_at = r.tank_ids.iter().filter_map(|t| proj.get(t).and_then(|p| p.runout_at)).min();
    }
}

/// Fetch loads and attach runouts using a fresh in-flight snapshot.
pub async fn fetch_full(conn: &mut PgConnection, ids: &[i64], now: DateTime<Utc>, s: &PlanSettings) -> AppResult<Vec<Load>> {
    let mut recs = fetch(conn, ids).await?;
    let snap = Snapshot::load(conn, s, DeliveryScope::IN_FLIGHT).await?;
    attach_runouts(&mut recs, &snap.project_all(now));
    Ok(recs.into_iter().map(|r| r.load).collect())
}

// ------------------------------------------------------------------ bulk insert

#[derive(Debug, Clone)]
pub struct NewDrop {
    pub seq: i16,
    pub site_id: i64,
    pub tank_id: i64,
    pub compartments: Vec<(i16, i32)>,
}

#[derive(Debug, Clone)]
pub struct NewEvent {
    pub from: Option<LoadStatus>,
    pub to: LoadStatus,
    pub at: DateTime<Utc>,
    pub user_id: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct NewLoad {
    pub status: LoadStatus,
    pub product_id: i64,
    pub terminal_id: i64,
    pub supplier_id: i64,
    pub contract_id: Option<i64>,
    pub truck_id: Option<i64>,
    pub start_at: Option<DateTime<Utc>>,
    pub end_at: Option<DateTime<Utc>>,
    pub rack: i64,
    pub freight: i64,
    pub tax: i64,
    pub check_status: Option<Severity>,
    pub created_by: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub drops: Vec<NewDrop>,
    pub events: Vec<NewEvent>,
}

impl NewLoad {
    pub fn gallons(&self) -> i32 {
        self.drops.iter().flat_map(|d| d.compartments.iter().map(|c| c.1)).sum()
    }
}

/// Insert loads with drops, compartments and events using one UNNEST statement per table.
pub async fn insert_loads(conn: &mut PgConnection, loads: &[NewLoad]) -> AppResult<Vec<i64>> {
    if loads.is_empty() {
        return Ok(Vec::new());
    }
    let n = i32::try_from(loads.len()).map_err(AppError::internal)?;
    let numbers: Vec<i32> = sqlx::query_scalar!(
        r#"SELECT nextval('load_number_seq')::int4 AS "n!" FROM generate_series(1, $1::int4)"#,
        n
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut status = Vec::new();
    let mut product = Vec::new();
    let mut terminal = Vec::new();
    let mut supplier = Vec::new();
    let mut contract: Vec<Option<i64>> = Vec::new();
    let mut truck: Vec<Option<i64>> = Vec::new();
    let mut start: Vec<Option<DateTime<Utc>>> = Vec::new();
    let mut end: Vec<Option<DateTime<Utc>>> = Vec::new();
    let mut gallons = Vec::new();
    let mut rack = Vec::new();
    let mut freight = Vec::new();
    let mut tax = Vec::new();
    let mut landed = Vec::new();
    let mut total = Vec::new();
    let mut check: Vec<Option<String>> = Vec::new();
    let mut created_by: Vec<Option<i64>> = Vec::new();
    let mut created_at = Vec::new();
    for l in loads {
        let g = l.gallons();
        let b = breakdown(l.rack, l.freight, l.tax, g);
        status.push(l.status.as_str().to_string());
        product.push(l.product_id);
        terminal.push(l.terminal_id);
        supplier.push(l.supplier_id);
        contract.push(l.contract_id);
        truck.push(l.truck_id);
        start.push(l.start_at);
        end.push(l.end_at);
        gallons.push(g);
        rack.push(l.rack);
        freight.push(l.freight);
        tax.push(l.tax);
        landed.push(b.landed_micros);
        total.push(b.total_cents);
        check.push(l.check_status.map(|c| c.as_str().to_string()));
        created_by.push(l.created_by);
        created_at.push(l.created_at);
    }
    let rows = sqlx::query!(
        r#"INSERT INTO loads (number, status, product_id, terminal_id, supplier_id, contract_id, truck_id,
                              start_at, end_at, gallons, rack_micros, freight_micros, tax_micros, landed_micros,
                              total_cents, check_status, created_by, created_at)
           SELECT * FROM UNNEST($1::int4[], $2::text[], $3::int8[], $4::int8[], $5::int8[], $6::int8[], $7::int8[],
                                $8::timestamptz[], $9::timestamptz[], $10::int4[], $11::int8[], $12::int8[],
                                $13::int8[], $14::int8[], $15::int8[], $16::text[], $17::int8[], $18::timestamptz[])
           RETURNING id, number"#,
        &numbers,
        &status,
        &product,
        &terminal,
        &supplier,
        &contract as &[Option<i64>],
        &truck as &[Option<i64>],
        &start as &[Option<DateTime<Utc>>],
        &end as &[Option<DateTime<Utc>>],
        &gallons,
        &rack,
        &freight,
        &tax,
        &landed,
        &total,
        &check as &[Option<String>],
        &created_by as &[Option<i64>],
        &created_at
    )
    .fetch_all(&mut *conn)
    .await?;
    let id_by_number: HashMap<i32, i64> = rows.into_iter().map(|r| (r.number, r.id)).collect();
    let ids: Vec<i64> = numbers
        .iter()
        .map(|n| id_by_number.get(n).copied().ok_or_else(|| AppError::Internal("load insert mismatch".into())))
        .collect::<AppResult<_>>()?;
    let pairs: Vec<(i64, &NewLoad)> = ids.iter().copied().zip(loads.iter()).collect();
    insert_drops(conn, &pairs).await?;
    let mut e_load = Vec::new();
    let mut e_from: Vec<Option<String>> = Vec::new();
    let mut e_to = Vec::new();
    let mut e_at = Vec::new();
    let mut e_user: Vec<Option<i64>> = Vec::new();
    for (id, l) in &pairs {
        for e in &l.events {
            e_load.push(*id);
            e_from.push(e.from.map(|s| s.as_str().to_string()));
            e_to.push(e.to.as_str().to_string());
            e_at.push(e.at);
            e_user.push(e.user_id);
        }
    }
    insert_events(conn, &e_load, &e_from, &e_to, &e_at, &e_user).await?;
    Ok(ids)
}

async fn insert_events(
    conn: &mut PgConnection,
    load: &[i64],
    from: &[Option<String>],
    to: &[String],
    at: &[DateTime<Utc>],
    user: &[Option<i64>],
) -> AppResult<()> {
    if load.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "INSERT INTO load_events (load_id, from_status, to_status, at, user_id)
         SELECT * FROM UNNEST($1::int8[], $2::text[], $3::text[], $4::timestamptz[], $5::int8[])",
        load,
        from as &[Option<String>],
        to,
        at,
        user as &[Option<i64>]
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// Insert drops + compartments for (load_id, load) pairs.
async fn insert_drops(conn: &mut PgConnection, pairs: &[(i64, &NewLoad)]) -> AppResult<()> {
    let mut d_load = Vec::new();
    let mut d_seq = Vec::new();
    let mut d_site = Vec::new();
    for (id, l) in pairs {
        for d in &l.drops {
            d_load.push(*id);
            d_seq.push(d.seq);
            d_site.push(d.site_id);
        }
    }
    let drop_rows = sqlx::query!(
        "INSERT INTO load_drops (load_id, seq, site_id)
         SELECT * FROM UNNEST($1::int8[], $2::int2[], $3::int8[]) RETURNING id, load_id, seq",
        &d_load,
        &d_seq,
        &d_site
    )
    .fetch_all(&mut *conn)
    .await?;
    let drop_ids: HashMap<(i64, i16), i64> = drop_rows.into_iter().map(|r| ((r.load_id, r.seq), r.id)).collect();
    let (mut c_load, mut c_pos, mut c_drop, mut c_site, mut c_tank, mut c_prod, mut c_gal) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (id, l) in pairs {
        for d in &l.drops {
            let drop_id = drop_ids
                .get(&(*id, d.seq))
                .copied()
                .ok_or_else(|| AppError::Internal("drop insert mismatch".into()))?;
            for (pos, gal) in &d.compartments {
                c_load.push(*id);
                c_pos.push(*pos);
                c_drop.push(drop_id);
                c_site.push(d.site_id);
                c_tank.push(d.tank_id);
                c_prod.push(l.product_id);
                c_gal.push(*gal);
            }
        }
    }
    sqlx::query!(
        "INSERT INTO load_compartments (load_id, position, drop_id, site_id, tank_id, product_id, gallons)
         SELECT * FROM UNNEST($1::int8[], $2::int2[], $3::int8[], $4::int8[], $5::int8[], $6::int8[], $7::int4[])",
        &c_load,
        &c_pos,
        &c_drop,
        &c_site,
        &c_tank,
        &c_prod,
        &c_gal
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

// ------------------------------------------------------------------ drop specs

#[derive(Debug, Clone)]
pub struct DropSpec {
    pub site_id: i64,
    /// (position, gallons); None = server split of the tank's target drop.
    pub compartments: Option<Vec<(i64, i64)>>,
}

#[derive(Debug, Clone)]
pub struct ResolvedDrop {
    pub site: SiteRef,
    pub pos: LatLon,
    pub tank_id: i64,
    pub params: TankParams,
    pub compartments: Vec<(i16, i32)>,
}

impl ResolvedDrop {
    pub fn gallons(&self) -> i32 {
        self.compartments.iter().map(|c| c.1).sum()
    }
}

/// Validate and resolve drops: 1..2 distinct sites with a tank of the product, compartment
/// positions 1..8 unique across the load, gallons 1..5000.
pub async fn resolve_drops(conn: &mut PgConnection, product: &Product, drops: &[DropSpec]) -> AppResult<Vec<ResolvedDrop>> {
    let mut fe = FieldErrors::new();
    if drops.is_empty() || drops.len() > 2 {
        fe.add("drops", "A load has one or two drops.");
        return fe.check().map(|_| Vec::new());
    }
    let mut seen_sites = HashSet::new();
    let mut out = Vec::new();
    let mut used_pos: HashSet<i16> = HashSet::new();
    let mut next_pos: i16 = 1;
    for (i, d) in drops.iter().enumerate() {
        if !seen_sites.insert(d.site_id) {
            fe.add(format!("drops[{i}].site_id"), "A site can appear only once per load.");
            continue;
        }
        let r = sqlx::query!(
            r#"SELECT s.id, s.code, s.name, s.city, s.lat::float8 AS "lat!", s.lon::float8 AS "lon!",
                      t.id AS "tank_id?", t.capacity_gal AS "cap?", t.safety_gal AS "safety?",
                      t.target_drop_gal AS "target?"
               FROM sites s LEFT JOIN tanks t ON t.site_id = s.id AND t.product_id = $2
               WHERE s.id = $1"#,
            d.site_id,
            product.id
        )
        .fetch_optional(&mut *conn)
        .await?;
        let Some(r) = r else {
            fe.add(format!("drops[{i}].site_id"), format!("Site {} does not exist.", d.site_id));
            continue;
        };
        let (Some(tank_id), Some(cap), Some(safety), Some(target)) = (r.tank_id, r.cap, r.safety, r.target) else {
            fe.add(format!("drops[{i}].site_id"), format!("{} has no {} tank.", r.name, product.name));
            continue;
        };
        let comps: Vec<(i16, i32)> = match &d.compartments {
            Some(cs) => {
                if cs.is_empty() || cs.len() > 8 {
                    fe.add(format!("drops[{i}].compartments"), "Use 1 to 8 compartments.");
                }
                let mut v = Vec::new();
                for (j, (pos, gal)) in cs.iter().enumerate() {
                    let f = format!("drops[{i}].compartments[{j}]");
                    let p = i16::try_from(*pos).ok().filter(|p| (1..=8).contains(p));
                    let g = i32::try_from(*gal).ok().filter(|g| (1..=5000).contains(g));
                    match (p, g) {
                        (None, _) => fe.add(format!("{f}.position"), "Position must be 1 to 8."),
                        (_, None) => fe.add(format!("{f}.gallons"), "Gallons must be 1 to 5,000."),
                        (Some(p), Some(g)) => v.push((p, g)),
                    }
                }
                v
            }
            None => split_standard(target, next_pos),
        };
        for (p, _) in &comps {
            if !used_pos.insert(*p) {
                fe.add(format!("drops[{i}].compartments"), format!("Compartment {p} is used twice."));
            }
            next_pos = next_pos.max(*p + 1);
        }
        if comps.is_empty() && d.compartments.is_none() {
            fe.add(format!("drops[{i}].compartments"), "No free compartment positions left.");
        }
        out.push(ResolvedDrop {
            site: SiteRef { id: r.id, code: r.code, name: r.name, city: r.city },
            pos: LatLon { lat: r.lat, lon: r.lon },
            tank_id,
            params: TankParams { capacity_gal: cap, safety_gal: safety, target_drop_gal: target },
            compartments: comps,
        });
    }
    fe.check()?;
    Ok(out)
}

pub fn drop_specs_from_input(drops: &[crate::model::DropInput]) -> Vec<DropSpec> {
    drops
        .iter()
        .map(|d| DropSpec {
            site_id: d.site_id,
            compartments: Some(d.compartments.iter().map(|c| (c.position, c.gallons)).collect()),
        })
        .collect()
}

// ------------------------------------------------------------------ pricing

#[derive(Debug, Clone)]
pub struct Priced {
    pub terminal: TerminalGeo,
    pub supplier: SupplierRef,
    pub contract_id: Option<i64>,
    pub allocation_remaining: Option<i64>,
    pub price: Option<PriceInfo>,
    pub rack: i64,
    pub freight: i64,
    pub tax: i64,
    pub why: FreightWhy,
    pub gallons: i32,
}

pub async fn product_or_422(conn: &mut PgConnection, product_id: i64) -> AppResult<Product> {
    super::reference::product(conn, product_id)
        .await?
        .ok_or_else(|| AppError::field("product_id", format!("Product {product_id} does not exist.")))
}

/// Price a source for the given drops (contract valid today, latest price, route freight, tax).
pub async fn price_source(
    conn: &mut PgConnection,
    clock: &Clock,
    s: &PlanSettings,
    product: &Product,
    (terminal_id, supplier_id): (i64, i64),
    drops: &[ResolvedDrop],
    exclude_load: Option<i64>,
) -> AppResult<Priced> {
    let mut fe = FieldErrors::new();
    let terminal = terminal_geo(conn, terminal_id).await?;
    let sup = supplier(conn, supplier_id).await?;
    if terminal.is_none() {
        fe.add("terminal_id", format!("Terminal {terminal_id} does not exist."));
    }
    if sup.is_none() {
        fe.add("supplier_id", format!("Supplier {supplier_id} does not exist."));
    }
    fe.check()?;
    let (Some(terminal), Some(sup)) = (terminal, sup) else {
        return Err(AppError::Internal("unreachable: validated above".into()));
    };
    let today = clock.now.date_naive();
    let contract = contract_for(conn, terminal_id, supplier_id, product.id, today, exclude_load).await?;
    let price = price_for(conn, terminal_id, supplier_id, product.id, today).await?;
    let stops: Vec<LatLon> = drops.iter().map(|d| d.pos).collect();
    let (why, freight) = route_freight(terminal.pos, &stops, s);
    Ok(Priced {
        terminal,
        supplier: sup,
        contract_id: contract.map(|c| c.0),
        allocation_remaining: contract.map(|c| c.1),
        price,
        rack: price.map_or(0, |p| p.micros),
        freight,
        tax: product.tax_micros_per_gal,
        why,
        gallons: drops.iter().map(ResolvedDrop::gallons).sum(),
    })
}

// ------------------------------------------------------------------ evaluation

#[derive(Debug, Clone, Copy)]
pub struct Placement {
    pub load_id: Option<i64>,
    pub truck_id: i64,
    pub start_at: DateTime<Utc>,
}

pub async fn evaluate_placement(
    conn: &mut PgConnection,
    clock: &Clock,
    s: &PlanSettings,
    product: &Product,
    priced: &Priced,
    drops: &[ResolvedDrop],
    pl: Placement,
) -> AppResult<(Evaluation, Trip)> {
    let truck = trucks_info(conn)
        .await?
        .into_iter()
        .find(|t| t.id == pl.truck_id)
        .ok_or_else(|| AppError::field("truck_id", format!("Truck {} does not exist.", pl.truck_id)))?;
    let window = clock.window(s);
    let shifts = sqlx::query!(
        "SELECT id, starts_at, ends_at, limit_minutes FROM shifts
         WHERE truck_id = $1 AND starts_at < $3 AND ends_at > $2 ORDER BY starts_at",
        truck.id,
        window.0 - Duration::hours(12),
        window.1 + Duration::hours(12)
    )
    .fetch_all(&mut *conn)
    .await?;
    let shift = shifts
        .iter()
        .find(|sh| sh.starts_at <= pl.start_at && pl.start_at < sh.ends_at)
        .or_else(|| shifts.iter().find(|sh| sh.starts_at < window.1 && sh.ends_at > window.0))
        .map(|sh| ShiftCtx { id: sh.id, starts_at: sh.starts_at, ends_at: sh.ends_at, limit_minutes: sh.limit_minutes });
    let others: Vec<OtherLoad> = sqlx::query!(
        r#"SELECT number, start_at AS "start_at!", end_at AS "end_at!" FROM loads
           WHERE truck_id = $1 AND id <> $2 AND start_at < $4 AND end_at > $3
           ORDER BY start_at"#,
        truck.id,
        pl.load_id.unwrap_or(0),
        window.0 - Duration::days(1),
        window.1 + Duration::days(1)
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| OtherLoad { code: code(r.number), start_at: r.start_at, end_at: r.end_at })
    .collect();
    let snap = Snapshot::load(conn, s, DeliveryScope { include_planned: true, exclude_load: pl.load_id }).await?;
    let extend = pl.start_at + Duration::hours(14);
    let ctx_drops: Vec<DropCtx> = drops
        .iter()
        .map(|d| DropCtx {
            site_id: d.site.id,
            tank_id: d.tank_id,
            label: format!("{} {}", d.site.name, product.name),
            pos: d.pos,
            params: d.params,
            projection: snap.project(d.tank_id, clock.now, Some(extend)),
            compartments: d.compartments.clone(),
        })
        .collect();
    let today = clock.now.date_naive();
    let cands = candidates(conn, product.id, today, pl.load_id).await?;
    let stops: Vec<LatLon> = drops.iter().map(|d| d.pos).collect();
    let best = best_landed(&rank_for(&cands, &stops, product.tax_micros_per_gal, priced.gallons, s));
    let pairs = truck.pairs();
    let input = EvalInput {
        now: clock.now,
        window,
        settings: s,
        start_at: pl.start_at,
        terminal_pos: priced.terminal.pos,
        truck_code: &truck.code,
        truck_compartments: &pairs,
        drops: ctx_drops,
        others_on_truck: &others,
        shift,
        landed: LandedCtx {
            contract_id: priced.contract_id,
            price: priced.price,
            tax_micros: priced.tax,
            allocation_remaining: priced.allocation_remaining,
            best_landed: best,
        },
    };
    Ok(evaluate(input))
}

fn blocking_conflict(e: &Evaluation) -> Option<AppError> {
    let i = e.issues.iter().find(|i| i.blocking)?;
    let (slug, title) = match i.code {
        IssueCode::Overlap => ("overlap", "Lane overlap"),
        IssueCode::BeforeNow => ("before-now", "Starts before now"),
        _ => ("outside-window", "Outside the plan window"),
    };
    Some(AppError::conflict(slug, title, i.message.clone()))
}

// ------------------------------------------------------------------ create

#[derive(Debug, Clone)]
pub struct CreateSpec {
    pub product_id: i64,
    pub source: Option<(i64, i64)>,
    pub drops: Vec<DropSpec>,
}

pub async fn create_load(
    conn: &mut PgConnection,
    clock: &Clock,
    s: &PlanSettings,
    user_id: Option<i64>,
    spec: CreateSpec,
) -> AppResult<i64> {
    let product = product_or_422(conn, spec.product_id).await?;
    let drops = resolve_drops(conn, &product, &spec.drops).await?;
    let gallons: i32 = drops.iter().map(ResolvedDrop::gallons).sum();
    let (terminal_id, supplier_id) = match spec.source {
        Some(src) => src,
        None => {
            let cands = candidates(conn, product.id, clock.now.date_naive(), None).await?;
            let stops: Vec<LatLon> = drops.iter().map(|d| d.pos).collect();
            let opts = rank_for(&cands, &stops, product.tax_micros_per_gal, gallons, s);
            let best = opts.iter().find(|o| o.rankable).ok_or_else(|| {
                AppError::field("terminal_id", "No terminal has a priced contract with allocation left for this volume today.")
            })?;
            (best.terminal.id, best.supplier.id)
        }
    };
    let priced = price_source(conn, clock, s, &product, (terminal_id, supplier_id), &drops, None).await?;
    if priced.contract_id.is_none() {
        return Err(AppError::field("supplier_id", "This supplier has no contract for this product at this terminal today."));
    }
    if priced.price.is_none() {
        return Err(AppError::field("supplier_id", "No rack price is posted for this supplier at this terminal."));
    }
    let nl = NewLoad {
        status: LoadStatus::Planned,
        product_id: product.id,
        terminal_id,
        supplier_id,
        contract_id: priced.contract_id,
        truck_id: None,
        start_at: None,
        end_at: None,
        rack: priced.rack,
        freight: priced.freight,
        tax: priced.tax,
        check_status: None,
        created_by: user_id,
        created_at: clock.now,
        drops: new_drops(&drops),
        events: vec![NewEvent { from: None, to: LoadStatus::Planned, at: clock.now, user_id }],
    };
    let ids = insert_loads(conn, &[nl]).await?;
    ids.first().copied().ok_or_else(|| AppError::Internal("insert returned no id".into()))
}

fn new_drops(drops: &[ResolvedDrop]) -> Vec<NewDrop> {
    drops
        .iter()
        .enumerate()
        .map(|(i, d)| NewDrop {
            seq: i16::try_from(i + 1).unwrap_or(1),
            site_id: d.site.id,
            tank_id: d.tank_id,
            compartments: d.compartments.clone(),
        })
        .collect()
}

// ------------------------------------------------------------------ patch

async fn lock_load(conn: &mut PgConnection, id: i64) -> AppResult<(i32, i32, String)> {
    let r = sqlx::query!("SELECT number, version, status FROM loads WHERE id = $1 FOR UPDATE", id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Load {id} does not exist.")))?;
    Ok((r.number, r.version, r.status))
}

fn stale(number: i32) -> AppError {
    AppError::conflict(
        "stale-version",
        "Load changed",
        format!("{} was changed by someone else. Reload and try again.", code(number)),
    )
}

pub async fn update_load(
    conn: &mut PgConnection,
    clock: &Clock,
    s: &PlanSettings,
    load_id: i64,
    patch: LoadPatch,
) -> AppResult<()> {
    let (number, version, status) = lock_load(conn, load_id).await?;
    if i64::from(version) != patch.version {
        return Err(stale(number));
    }
    if status != LoadStatus::Planned.as_str() {
        return Err(AppError::conflict(
            "not-planned",
            "Load is not planned",
            format!("{} is {status}; only planned loads can be changed.", code(number)),
        ));
    }
    let rec = fetch(conn, &[load_id])
        .await?
        .pop()
        .ok_or_else(|| AppError::NotFound(format!("Load {load_id} does not exist.")))?;
    let placement: Option<(i64, DateTime<Utc>)> = match (patch.truck_id, patch.start_at) {
        (None, None) => rec.load.truck_id.zip(rec.load.start_at),
        (Some(Some(t)), Some(Some(at))) => {
            if !is_snapped(at) {
                return Err(AppError::field("start_at", "Start must be on a 15-minute boundary."));
            }
            Some((t, at))
        }
        (Some(None), Some(None)) => None,
        _ => {
            let mut fe = FieldErrors::new();
            fe.add("truck_id", "Set truck_id and start_at together (both null to unassign).");
            fe.add("start_at", "Set truck_id and start_at together (both null to unassign).");
            return Err(AppError::Validation(fe_map(fe)));
        }
    };
    let product = product_or_422(conn, rec.load.product.id).await?;
    let specs = match &patch.drops {
        Some(d) => drop_specs_from_input(d),
        None => rec.drop_specs(),
    };
    let drops = resolve_drops(conn, &product, &specs).await?;
    let terminal_id = patch.terminal_id.unwrap_or(rec.load.terminal.id);
    let supplier_id = patch.supplier_id.unwrap_or(rec.load.supplier.id);
    let priced = price_source(conn, clock, s, &product, (terminal_id, supplier_id), &drops, Some(load_id)).await?;
    if priced.contract_id.is_none() {
        return Err(AppError::field("supplier_id", "This supplier has no contract for this product at this terminal today."));
    }
    let (end_at, check) = match placement {
        Some((truck_id, start_at)) => {
            let pl = Placement { load_id: Some(load_id), truck_id, start_at };
            let (eval, trip) = evaluate_placement(conn, clock, s, &product, &priced, &drops, pl).await?;
            if let Some(err) = blocking_conflict(&eval) {
                return Err(err);
            }
            (Some(trip.end_at), Some(eval.overall.as_str().to_string()))
        }
        None => (None, None),
    };
    let b = breakdown(priced.rack, priced.freight, priced.tax, priced.gallons);
    let updated = sqlx::query_scalar!(
        "UPDATE loads SET truck_id = $3, start_at = $4, end_at = $5, terminal_id = $6, supplier_id = $7,
                contract_id = $8, gallons = $9, rack_micros = $10, freight_micros = $11, tax_micros = $12,
                landed_micros = $13, total_cents = $14, check_status = $15, version = version + 1, updated_at = now()
         WHERE id = $1 AND version = $2 RETURNING id",
        load_id,
        version,
        placement.map(|p| p.0),
        placement.map(|p| p.1),
        end_at,
        terminal_id,
        supplier_id,
        priced.contract_id,
        priced.gallons,
        b.rack_micros,
        b.freight_micros,
        b.tax_micros,
        b.landed_micros,
        b.total_cents,
        check
    )
    .fetch_optional(&mut *conn)
    .await?;
    if updated.is_none() {
        return Err(stale(number));
    }
    if patch.drops.is_some() {
        sqlx::query!("DELETE FROM load_drops WHERE load_id = $1", load_id).execute(&mut *conn).await?;
        let nl = NewLoad {
            status: LoadStatus::Planned,
            product_id: product.id,
            terminal_id,
            supplier_id,
            contract_id: priced.contract_id,
            truck_id: None,
            start_at: None,
            end_at: None,
            rack: priced.rack,
            freight: priced.freight,
            tax: priced.tax,
            check_status: None,
            created_by: None,
            created_at: clock.now,
            drops: new_drops(&drops),
            events: Vec::new(),
        };
        insert_drops(conn, &[(load_id, &nl)]).await?;
    }
    Ok(())
}

fn fe_map(fe: FieldErrors) -> BTreeMap<String, Vec<String>> {
    match fe.check() {
        Err(AppError::Validation(m)) => m,
        _ => BTreeMap::new(),
    }
}

// ------------------------------------------------------------------ advance

pub async fn advance_load(
    conn: &mut PgConnection,
    clock: &Clock,
    s: &PlanSettings,
    user_id: Option<i64>,
    load_id: i64,
    to: LoadStatus,
    expected_version: i64,
) -> AppResult<()> {
    let (number, version, status) = lock_load(conn, load_id).await?;
    if i64::from(version) != expected_version {
        return Err(stale(number));
    }
    let from = LoadStatus::parse(&status).ok_or_else(|| AppError::Internal(format!("bad status {status}")))?;
    if from.next() != Some(to) {
        let detail = match from.next() {
            None => format!("{} is already Delivered.", code(number)),
            Some(_) if to <= from => format!("{} is already {}.", code(number), from.label()),
            Some(_) => {
                let need = match to {
                    LoadStatus::Loaded => LoadStatus::Dispatched,
                    LoadStatus::Delivered => LoadStatus::Loaded,
                    _ => LoadStatus::Planned,
                };
                format!("{} can't move to {} before it is {}.", code(number), to.label(), need.label())
            }
        };
        return Err(AppError::conflict("invalid-transition", "Invalid status transition", detail));
    }
    let rec = fetch(conn, &[load_id])
        .await?
        .pop()
        .ok_or_else(|| AppError::NotFound(format!("Load {load_id} does not exist.")))?;
    if to == LoadStatus::Dispatched && rec.load.truck_id.is_none() {
        return Err(AppError::conflict(
            "invalid-transition",
            "Invalid status transition",
            format!("Assign {} to a truck before dispatching it.", code(number)),
        ));
    }
    if to == LoadStatus::Delivered {
        let snap = Snapshot::load(conn, s, DeliveryScope { include_planned: false, exclude_load: Some(load_id) }).await?;
        deliver_readings(conn, &snap, &rec, clock.now).await?;
    }
    sqlx::query!(
        "UPDATE loads SET status = $2, version = version + 1, updated_at = now() WHERE id = $1",
        load_id,
        to.as_str()
    )
    .execute(&mut *conn)
    .await?;
    insert_events(
        conn,
        &[load_id],
        &[Some(from.as_str().to_string())],
        &[to.as_str().to_string()],
        &[clock.now],
        &[user_id],
    )
    .await?;
    Ok(())
}

/// Append a `delivery` reading per tank at `at`: projected level + delivered, capped at capacity.
async fn deliver_readings(conn: &mut PgConnection, snap: &Snapshot, rec: &LoadRec, at: DateTime<Utc>) -> AppResult<()> {
    let mut tanks = Vec::new();
    let mut gals = Vec::new();
    for d in &rec.load.drops {
        let Some(t) = snap.tank(d.tank_id) else { continue };
        let level = snap.project(d.tank_id, at, None).map_or(0, |p| p.gallons_now);
        tanks.push(d.tank_id);
        gals.push((level + d.gallons).min(t.params.capacity_gal));
    }
    let ats = vec![at; tanks.len()];
    let src = vec!["delivery".to_string(); tanks.len()];
    upsert_readings(conn, &tanks, &ats, &gals, &src).await
}

/// Bulk upsert of readings (last write for a (tank, time) key wins).
pub async fn upsert_readings(
    conn: &mut PgConnection,
    tanks: &[i64],
    ats: &[DateTime<Utc>],
    gals: &[i32],
    sources: &[String],
) -> AppResult<()> {
    if tanks.is_empty() {
        return Ok(());
    }
    sqlx::query!(
        "INSERT INTO tank_readings (tank_id, read_at, gallons, source)
         SELECT * FROM UNNEST($1::int8[], $2::timestamptz[], $3::int4[], $4::text[])
         ON CONFLICT (tank_id, read_at) DO UPDATE SET gallons = EXCLUDED.gallons, source = EXCLUDED.source",
        tanks,
        ats,
        gals,
        sources
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

// ------------------------------------------------------------------ detail

pub async fn detail(conn: &mut PgConnection, clock: &Clock, s: &PlanSettings, load_id: i64) -> AppResult<LoadDetail> {
    let mut recs = fetch(conn, &[load_id]).await?;
    let snap = Snapshot::load(conn, s, DeliveryScope::IN_FLIGHT).await?;
    attach_runouts(&mut recs, &snap.project_all(clock.now));
    let rec = recs.pop().ok_or_else(|| AppError::NotFound(format!("Load {load_id} does not exist.")))?;
    let events = sqlx::query!(
        "SELECT e.id, e.from_status, e.to_status, e.at, u.name AS \"user_name?\"
         FROM load_events e LEFT JOIN users u ON u.id = e.user_id
         WHERE e.load_id = $1 ORDER BY e.at, e.id",
        load_id
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .filter_map(|e| {
        Some(LoadEvent {
            id: e.id,
            from_status: e.from_status.as_deref().and_then(LoadStatus::parse),
            to_status: LoadStatus::parse(&e.to_status)?,
            at: e.at,
            user_name: e.user_name,
        })
    })
    .collect();
    let evaluation = match (rec.load.status, rec.load.truck_id, rec.load.start_at) {
        (LoadStatus::Planned, Some(truck_id), Some(start_at)) => {
            let product = product_or_422(conn, rec.load.product.id).await?;
            let drops = resolve_drops(conn, &product, &rec.drop_specs()).await?;
            let priced = price_source(
                conn,
                clock,
                s,
                &product,
                (rec.load.terminal.id, rec.load.supplier.id),
                &drops,
                Some(load_id),
            )
            .await?;
            let pl = Placement { load_id: Some(load_id), truck_id, start_at };
            Some(evaluate_placement(conn, clock, s, &product, &priced, &drops, pl).await?.0)
        }
        _ => None,
    };
    let cost = breakdown(rec.rack, rec.freight, rec.tax, rec.load.gallons);
    Ok(LoadDetail { load: rec.load, cost, events, evaluation })
}

// ------------------------------------------------------------------ listing

pub async fn counts(conn: &mut PgConnection) -> AppResult<StatusCounts> {
    let r = sqlx::query!(
        r#"SELECT COUNT(*) AS "all!",
                  COUNT(*) FILTER (WHERE status = 'planned') AS "planned!",
                  COUNT(*) FILTER (WHERE status = 'dispatched') AS "dispatched!",
                  COUNT(*) FILTER (WHERE status = 'loaded') AS "loaded!",
                  COUNT(*) FILTER (WHERE status = 'delivered') AS "delivered!"
           FROM loads"#
    )
    .fetch_one(&mut *conn)
    .await?;
    Ok(StatusCounts { all: r.all, planned: r.planned, dispatched: r.dispatched, loaded: r.loaded, delivered: r.delivered })
}

/// Keyset cursor over (start_at DESC NULLS FIRST, id DESC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub start_at: Option<DateTime<Utc>>,
    pub id: i64,
}

impl Cursor {
    pub fn encode(&self) -> String {
        let ts = self.start_at.map_or_else(|| "n".to_string(), |t| t.timestamp_micros().to_string());
        hex::encode(format!("{ts}.{}", self.id))
    }
    pub fn decode(s: &str) -> Option<Cursor> {
        let raw = String::from_utf8(hex::decode(s).ok()?).ok()?;
        let (ts, id) = raw.split_once('.')?;
        let id: i64 = id.parse().ok()?;
        let start_at = if ts == "n" { None } else { Some(DateTime::from_timestamp_micros(ts.parse().ok()?)?) };
        Some(Cursor { start_at, id })
    }
}

/// One page of load ids (newest start first, unassigned first) and the next cursor.
pub async fn page_ids(
    conn: &mut PgConnection,
    status: Option<LoadStatus>,
    cursor: Option<Cursor>,
    limit: i64,
) -> AppResult<(Vec<i64>, Option<Cursor>)> {
    let rows = sqlx::query!(
        r#"SELECT id, start_at FROM loads
           WHERE ($1::text IS NULL OR status = $1)
             AND ($2::bool IS FALSE
                  OR ($3::timestamptz IS NULL AND ((start_at IS NULL AND id < $4) OR start_at IS NOT NULL))
                  OR ($3::timestamptz IS NOT NULL AND (start_at < $3 OR (start_at = $3 AND id < $4))))
           ORDER BY start_at DESC NULLS FIRST, id DESC
           LIMIT $5"#,
        status.map(|s| s.as_str()),
        cursor.is_some(),
        cursor.and_then(|c| c.start_at),
        cursor.map_or(0, |c| c.id),
        limit + 1
    )
    .fetch_all(&mut *conn)
    .await?;
    let has_more = i64::try_from(rows.len()).unwrap_or(0) > limit;
    let rows: Vec<_> = rows.into_iter().take(usize::try_from(limit).unwrap_or(0)).collect();
    let next = if has_more { rows.last().map(|r| Cursor { start_at: r.start_at, id: r.id }) } else { None };
    Ok((rows.into_iter().map(|r| r.id).collect(), next))
}

/// Placed loads overlapping the window: (truck_id, load_id) ordered by start.
pub async fn placed_in(conn: &mut PgConnection, from: DateTime<Utc>, to: DateTime<Utc>) -> AppResult<Vec<(i64, i64)>> {
    let rows = sqlx::query!(
        r#"SELECT id, truck_id AS "truck_id!" FROM loads
           WHERE truck_id IS NOT NULL AND start_at < $2 AND end_at > $1 ORDER BY start_at, id"#,
        from,
        to
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|r| (r.truck_id, r.id)).collect())
}

pub async fn unassigned_ids(conn: &mut PgConnection) -> AppResult<Vec<i64>> {
    Ok(sqlx::query_scalar!("SELECT id FROM loads WHERE truck_id IS NULL ORDER BY id")
        .fetch_all(&mut *conn)
        .await?)
}

// ------------------------------------------------------------------ suggest

/// Create planned loads for tanks that need a delivery (window open or below safety) and are
/// not covered by an undelivered load. Idempotent: covered tanks are skipped.
pub async fn suggest(conn: &mut PgConnection, clock: &Clock, s: &PlanSettings, user_id: Option<i64>) -> AppResult<(Vec<i64>, i32)> {
    let snap = Snapshot::load(conn, s, DeliveryScope::IN_FLIGHT).await?;
    let proj = snap.project_all(clock.now);
    let covered: HashSet<i64> = sqlx::query_scalar!(
        "SELECT DISTINCT c.tank_id FROM load_compartments c JOIN loads l ON l.id = c.load_id WHERE l.status <> 'delivered'"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .collect();
    let needy: Vec<Needy> = snap
        .tanks
        .iter()
        .filter(|t| !covered.contains(&t.tank_id))
        .filter_map(|t| {
            let p = proj.get(&t.tank_id)?;
            let needs = p.window.open_now || p.gallons_now < t.params.safety_gal;
            needs.then(|| Needy {
                tank_id: t.tank_id,
                site_id: t.site.id,
                product_id: t.product.id,
                pos: t.pos,
                gallons: t.params.target_drop_gal,
                urgency_minutes: Some(p.minutes_to_safety().unwrap_or(i32::MAX)),
            })
        })
        .collect();
    let products = super::reference::products(conn).await?;
    let today = clock.now.date_naive();
    let mut cands_by_product: HashMap<i64, Vec<super::buying::CandRow>> = HashMap::new();
    for p in &products {
        cands_by_product.insert(p.id, candidates(conn, p.id, today, None).await?);
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for g in group(&needy, STANDARD_TRUCK_GAL, MAX_PAIR_M) {
        groups.push(g);
    }
    let mut new_loads = Vec::new();
    let mut uncovered = 0i32;
    let mut queue: std::collections::VecDeque<Vec<usize>> = groups.into();
    while let Some(g) = queue.pop_front() {
        let product_id = needy[g[0]].product_id;
        let Some(product) = products.iter().find(|p| p.id == product_id) else { continue };
        let Some(cands) = cands_by_product.get_mut(&product_id) else { continue };
        let stops: Vec<LatLon> = g.iter().map(|&i| needy[i].pos).collect();
        let gallons: i32 = g.iter().map(|&i| needy[i].gallons).sum();
        let opts = rank_for(cands, &stops, product.tax_micros_per_gal, gallons, s);
        let Some(best) = opts.into_iter().find(|o| o.rankable) else {
            if g.len() > 1 {
                for i in g {
                    queue.push_back(vec![i]);
                }
            } else {
                uncovered += 1;
            }
            continue;
        };
        if let Some(c) = cands.iter_mut().find(|c| c.contract_id == best.contract_id) {
            c.used_gal += i64::from(gallons);
        }
        let mut next_pos: i16 = 1;
        let drops: Vec<NewDrop> = g
            .iter()
            .enumerate()
            .map(|(k, &i)| {
                let comps = split_standard(needy[i].gallons, next_pos);
                next_pos += i16::try_from(comps.len()).unwrap_or(0);
                NewDrop {
                    seq: i16::try_from(k + 1).unwrap_or(1),
                    site_id: needy[i].site_id,
                    tank_id: needy[i].tank_id,
                    compartments: comps,
                }
            })
            .collect();
        new_loads.push(NewLoad {
            status: LoadStatus::Planned,
            product_id,
            terminal_id: best.terminal.id,
            supplier_id: best.supplier.id,
            contract_id: Some(best.contract_id),
            truck_id: None,
            start_at: None,
            end_at: None,
            rack: best.rack_micros,
            freight: best.freight_micros,
            tax: best.tax_micros,
            check_status: None,
            created_by: user_id,
            created_at: clock.now,
            drops,
            events: vec![NewEvent { from: None, to: LoadStatus::Planned, at: clock.now, user_id }],
        });
    }
    let ids = insert_loads(conn, &new_loads).await?;
    Ok((ids, uncovered))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_roundtrip() {
        let c = Cursor { start_at: DateTime::from_timestamp(1_700_000_000, 0), id: 42 };
        assert_eq!(Cursor::decode(&c.encode()), Some(c));
        let n = Cursor { start_at: None, id: 7 };
        assert_eq!(Cursor::decode(&n.encode()), Some(n));
        assert_eq!(Cursor::decode("zz"), None);
        assert_eq!(code(1042), "L-1042");
    }
}
