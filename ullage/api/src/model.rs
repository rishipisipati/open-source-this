//! API data shapes (request/response DTOs). Names mirror `components.schemas` in
//! `handoff/arch/openapi.yaml`; the contract test compares them.
//!
//! These are plain data types: no IO, no business rules.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

pub type Ts = DateTime<Utc>; // convenience alias for non-schema code

/// green = OK, amber = watch, red = runout / does not fit / over limit. Ordered: worst = max.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Green,
    Amber,
    Red,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Green => "green",
            Severity::Amber => "amber",
            Severity::Red => "red",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "green" => Some(Severity::Green),
            "amber" => Some(Severity::Amber),
            "red" => Some(Severity::Red),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ProductCode {
    Regular,
    Premium,
    Diesel,
}

impl ProductCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ProductCode::Regular => "regular",
            ProductCode::Premium => "premium",
            ProductCode::Diesel => "diesel",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "regular" => Some(ProductCode::Regular),
            "premium" => Some(ProductCode::Premium),
            "diesel" => Some(ProductCode::Diesel),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum LoadStatus {
    Planned,
    Dispatched,
    Loaded,
    Delivered,
}

impl LoadStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            LoadStatus::Planned => "planned",
            LoadStatus::Dispatched => "dispatched",
            LoadStatus::Loaded => "loaded",
            LoadStatus::Delivered => "delivered",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "planned" => Some(LoadStatus::Planned),
            "dispatched" => Some(LoadStatus::Dispatched),
            "loaded" => Some(LoadStatus::Loaded),
            "delivered" => Some(LoadStatus::Delivered),
            _ => None,
        }
    }
    pub fn next(self) -> Option<Self> {
        match self {
            LoadStatus::Planned => Some(LoadStatus::Dispatched),
            LoadStatus::Dispatched => Some(LoadStatus::Loaded),
            LoadStatus::Loaded => Some(LoadStatus::Delivered),
            LoadStatus::Delivered => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            LoadStatus::Planned => "Planned",
            LoadStatus::Dispatched => "Dispatched",
            LoadStatus::Loaded => "Loaded",
            LoadStatus::Delivered => "Delivered",
        }
    }
}

// ------------------------------------------------------------------ errors

#[derive(Debug, Serialize, ToSchema)]
pub struct Problem {
    #[serde(rename = "type")]
    pub type_: String,
    pub title: String,
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<std::collections::BTreeMap<String, Vec<String>>>,
}

// ------------------------------------------------------------------ auth

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct User {
    pub id: i64,
    pub email: String,
    pub name: String,
}

// ------------------------------------------------------------------ sim

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct TimeWindow {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq, Eq)]
pub struct StepLog {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub deliveries_landed: i32,
    pub tanks_below_safety: i32,
    pub tanks_run_dry: i32,
    pub rack_prices_changed: i32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SimClock {
    pub now: DateTime<Utc>,
    pub seed: i64,
    pub step_count: i32,
    pub plan_window: TimeWindow,
    #[schema(required = true)]
    pub last_step: Option<StepLog>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct SimStepRequest {
    pub hours: i64,
}

#[derive(Debug, Default, Deserialize, ToSchema)]
pub struct SimResetRequest {
    pub seed: Option<i64>,
}

// ------------------------------------------------------------------ reference

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ProductRef {
    pub id: i64,
    pub code: ProductCode,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Product {
    pub id: i64,
    pub code: ProductCode,
    pub name: String,
    pub tax_micros_per_gal: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SiteRef {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub city: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Tank {
    pub id: i64,
    pub product_id: i64,
    pub capacity_gal: i32,
    pub safety_gal: i32,
    pub target_drop_gal: i32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Site {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub city: String,
    pub lat: f64,
    pub lon: f64,
    pub tanks: Vec<Tank>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TerminalRef {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub city: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SupplierRef {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Contract {
    pub id: i64,
    pub supplier: SupplierRef,
    pub product_id: i64,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub allocation_gal: i32,
    pub allocation_remaining_gal: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Terminal {
    pub id: i64,
    pub code: String,
    pub name: String,
    pub city: String,
    pub lat: f64,
    pub lon: f64,
    pub contracts: Vec<Contract>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Compartment {
    pub position: i16,
    pub capacity_gal: i32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Shift {
    pub id: i64,
    pub driver_name: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub limit_minutes: i32,
    pub legal_max_minutes: i32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TruckRef {
    pub id: i64,
    pub code: String,
    pub compartments: Vec<Compartment>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Truck {
    pub id: i64,
    pub code: String,
    pub compartments: Vec<Compartment>,
    pub capacity_gal: i32,
    #[schema(required = true)]
    pub shift: Option<Shift>,
}

// ------------------------------------------------------------------ inventory

/// Opens when ullage >= target_drop_gal; closes when projected stock reaches safety_gal.
#[derive(Debug, Clone, Copy, Serialize, ToSchema, PartialEq, Eq)]
pub struct ReorderWindow {
    #[schema(required = true)]
    pub opens_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    pub closes_at: Option<DateTime<Utc>>,
    pub open_now: bool,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Sparkline {
    pub step_minutes: i32,
    pub history: Vec<i32>,
    pub forecast: Vec<i32>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InventoryRow {
    pub tank_id: i64,
    pub site: SiteRef,
    pub product: ProductRef,
    pub capacity_gal: i32,
    pub safety_gal: i32,
    #[schema(required = true)]
    pub gallons: Option<i32>,
    pub fill_pct: i32,
    #[schema(required = true)]
    pub runout_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    pub minutes_to_runout: Option<i32>,
    pub severity: Severity,
    pub reorder_window: ReorderWindow,
    pub sparkline: Sparkline,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InventorySummary {
    pub runout_lt_12h: i32,
    pub in_reorder_window: i32,
    pub healthy: i32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct InventoryResponse {
    pub as_of: DateTime<Utc>,
    pub summary: InventorySummary,
    pub rows: Vec<InventoryRow>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
pub struct LevelPoint {
    pub at: DateTime<Utc>,
    pub gallons: i32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RunoutWhy {
    pub reading_gallons: i32,
    pub reading_at: DateTime<Utc>,
    pub avg_rate_gal_per_hour: i32,
    pub safety_gal: i32,
    #[schema(required = true)]
    pub minutes_to_safety: Option<i32>,
    #[schema(required = true)]
    pub minutes_to_runout: Option<i32>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TankDetail {
    pub tank_id: i64,
    pub product: ProductRef,
    pub capacity_gal: i32,
    pub safety_gal: i32,
    pub target_drop_gal: i32,
    #[schema(required = true)]
    pub gallons: Option<i32>,
    #[schema(required = true)]
    pub runout_at: Option<DateTime<Utc>>,
    pub severity: Severity,
    pub reorder_window: ReorderWindow,
    pub history: Vec<LevelPoint>,
    pub projection: Vec<LevelPoint>,
    #[schema(required = true)]
    pub why: Option<RunoutWhy>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SiteInventory {
    pub site: SiteRef,
    pub as_of: DateTime<Utc>,
    pub tanks: Vec<TankDetail>,
}

// ------------------------------------------------------------------ buying

/// freight_micros = road_m / 1000 x rate; road_m = haversine x road_factor_milli / 1000.
#[derive(Debug, Clone, Copy, Serialize, ToSchema, PartialEq, Eq)]
pub struct FreightWhy {
    pub straight_m: i64,
    pub road_factor_milli: i32,
    pub road_m: i64,
    pub freight_rate_micros_per_gal_km: i64,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExcludedReason {
    AllocationExhausted,
    NoPriceToday,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct BuyOption {
    #[schema(required = true)]
    pub rank: Option<i32>,
    pub terminal: TerminalRef,
    pub supplier: SupplierRef,
    pub contract_id: i64,
    pub rack_price_id: i64,
    pub rack_micros: i64,
    pub freight_micros: i64,
    pub tax_micros: i64,
    pub landed_micros: i64,
    pub total_cents: i64,
    pub allocation_gal: i32,
    pub allocation_remaining_gal: i64,
    pub rankable: bool,
    #[schema(required = true)]
    pub excluded_reason: Option<ExcludedReason>,
    pub why: FreightWhy,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct BestBuyResponse {
    pub as_of: DateTime<Utc>,
    pub product_id: i64,
    pub site_id: i64,
    pub gallons: i32,
    pub options: Vec<BuyOption>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RackPrice {
    pub id: i64,
    pub date: NaiveDate,
    pub terminal_id: i64,
    pub supplier_id: i64,
    pub product_id: i64,
    pub price_micros: i64,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct RackPriceList {
    pub date: NaiveDate,
    pub items: Vec<RackPrice>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct RackPricePatch {
    pub price_micros: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PricePoint {
    pub date: NaiveDate,
    pub price_micros: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PriceSeries {
    pub terminal_id: i64,
    pub supplier_id: i64,
    pub points: Vec<PricePoint>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PriceHistoryResponse {
    pub product_id: i64,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub series: Vec<PriceSeries>,
}

// ------------------------------------------------------------------ load inputs

#[derive(Debug, Clone, Copy, Deserialize, ToSchema, PartialEq, Eq)]
pub struct CompartmentInput {
    pub position: i64,
    pub gallons: i64,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct DropInput {
    pub site_id: i64,
    pub compartments: Vec<CompartmentInput>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct LoadCreateDrop {
    pub site_id: i64,
    #[serde(default)]
    pub compartments: Option<Vec<CompartmentInput>>,
}

/// Omit terminal_id + supplier_id to use the current best buy; omit a drop's compartments for a server split.
#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct LoadCreate {
    pub product_id: i64,
    #[serde(default)]
    pub terminal_id: Option<i64>,
    #[serde(default)]
    pub supplier_id: Option<i64>,
    pub drops: Vec<LoadCreateDrop>,
}

/// Distinguishes an absent field (`None`) from an explicit `null` (`Some(None)`).
fn double_option<'de, T, D>(de: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(de).map(Some)
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct LoadPatch {
    pub version: i64,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<i64>)]
    pub truck_id: Option<Option<i64>>,
    #[serde(default, deserialize_with = "double_option")]
    #[schema(value_type = Option<DateTime<Utc>>)]
    pub start_at: Option<Option<DateTime<Utc>>>,
    #[serde(default)]
    pub terminal_id: Option<i64>,
    #[serde(default)]
    pub supplier_id: Option<i64>,
    #[serde(default)]
    pub drops: Option<Vec<DropInput>>,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct AdvanceRequest {
    pub to: LoadStatus,
    pub version: i64,
}

#[derive(Debug, Clone, Deserialize, ToSchema)]
pub struct EvaluateRequest {
    #[serde(default)]
    pub load_id: Option<i64>,
    pub product_id: i64,
    pub truck_id: i64,
    pub start_at: DateTime<Utc>,
    pub terminal_id: i64,
    pub supplier_id: i64,
    pub drops: Vec<DropInput>,
}

// ------------------------------------------------------------------ loads

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LoadDrop {
    pub seq: i16,
    pub site: SiteRef,
    pub tank_id: i64,
    pub gallons: i32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LoadCompartment {
    pub position: i16,
    pub site_id: i64,
    pub gallons: i32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Load {
    pub id: i64,
    pub code: String,
    pub status: LoadStatus,
    pub version: i32,
    pub product: ProductRef,
    pub terminal: TerminalRef,
    pub supplier: SupplierRef,
    #[schema(required = true)]
    pub truck_id: Option<i64>,
    #[schema(required = true)]
    pub start_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    pub end_at: Option<DateTime<Utc>>,
    pub gallons: i32,
    pub drops: Vec<LoadDrop>,
    pub compartments: Vec<LoadCompartment>,
    pub landed_micros: i64,
    pub total_cents: i64,
    #[schema(required = true)]
    pub check_status: Option<Severity>,
    #[schema(required = true)]
    pub earliest_runout_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LoadEvent {
    pub id: i64,
    #[schema(required = true)]
    pub from_status: Option<LoadStatus>,
    pub to_status: LoadStatus,
    pub at: DateTime<Utc>,
    #[schema(required = true)]
    pub user_name: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema, PartialEq, Eq)]
pub struct CostBreakdown {
    pub rack_micros: i64,
    pub freight_micros: i64,
    pub tax_micros: i64,
    pub landed_micros: i64,
    pub rack_cents: i64,
    pub freight_cents: i64,
    pub tax_cents: i64,
    pub total_cents: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LoadDetail {
    pub load: Load,
    pub cost: CostBreakdown,
    pub events: Vec<LoadEvent>,
    #[schema(required = true)]
    pub evaluation: Option<Evaluation>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct StatusCounts {
    pub all: i64,
    pub planned: i64,
    pub dispatched: i64,
    pub loaded: i64,
    pub delivered: i64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct LoadPage {
    pub counts: StatusCounts,
    pub items: Vec<Load>,
    #[schema(required = true)]
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct SuggestResponse {
    pub created: Vec<Load>,
    pub tanks_uncovered: i32,
}

// ------------------------------------------------------------------ dispatch

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Lane {
    pub truck: TruckRef,
    #[schema(required = true)]
    pub shift: Option<Shift>,
    pub used_minutes: i32,
    pub shift_severity: Severity,
    pub loads: Vec<Load>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct DispatchBoard {
    pub now: DateTime<Utc>,
    pub window: TimeWindow,
    pub snap_minutes: i32,
    pub lanes: Vec<Lane>,
    pub unassigned: Vec<Load>,
}

// ------------------------------------------------------------------ evaluation

#[derive(Debug, Clone, Copy, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IssueCode {
    Overlap,
    BeforeNow,
    OutsideWindow,
    NoShift,
    OverLegalMax,
    CompartmentMissing,
    CompartmentOverCapacity,
    TankOverfill,
    AllocationExceeded,
    NoPriceToday,
    NoContract,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Issue {
    pub code: IssueCode,
    pub message: String,
    pub blocking: bool,
}

#[derive(Debug, Clone, Copy, Serialize, ToSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LegKind {
    Load,
    Drive,
    Unload,
    Return,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TripLeg {
    pub kind: LegKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to_site_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub road_m: Option<i64>,
    pub minutes: i32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EvalTrip {
    pub start_at: DateTime<Utc>,
    pub end_at: DateTime<Utc>,
    pub duration_minutes: i32,
    pub legs: Vec<TripLeg>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EvalDrop {
    pub site_id: i64,
    pub tank_id: i64,
    pub arrival_at: DateTime<Utc>,
    #[schema(required = true)]
    pub runout_at: Option<DateTime<Utc>>,
    #[schema(required = true)]
    pub margin_minutes: Option<i32>,
    pub runout_severity: Severity,
    pub projected_gallons_at_arrival: i32,
    pub capacity_gal: i32,
    pub ullage_at_arrival_gal: i32,
    pub delivered_gal: i32,
    pub fits: bool,
    pub fit_severity: Severity,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EvalCompartment {
    pub position: i16,
    #[schema(required = true)]
    pub capacity_gal: Option<i32>,
    pub site_id: i64,
    pub gallons: i32,
    pub over_by_gal: i32,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EvalShift {
    #[schema(required = true)]
    pub shift_id: Option<i64>,
    pub used_minutes: i32,
    pub limit_minutes: i32,
    pub legal_max_minutes: i32,
    pub severity: Severity,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct EvalLanded {
    #[schema(required = true)]
    pub contract_id: Option<i64>,
    pub rack_micros: i64,
    pub freight_micros: i64,
    pub tax_micros: i64,
    pub landed_micros: i64,
    pub best_landed_micros: i64,
    pub delta_vs_best_micros: i64,
    pub total_cents: i64,
    pub allocation_remaining_gal: i64,
    pub severity: Severity,
    pub why: FreightWhy,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Evaluation {
    pub overall: Severity,
    pub evaluated_at: DateTime<Utc>,
    pub trip: EvalTrip,
    pub drops: Vec<EvalDrop>,
    pub compartments: Vec<EvalCompartment>,
    pub shift: EvalShift,
    pub landed: EvalLanded,
    pub issues: Vec<Issue>,
}
