//! utoipa-generated OpenAPI document. The contract test compares it with
//! `handoff/arch/openapi.yaml` (the frozen source of truth).

use utoipa::OpenApi;

use crate::http::{api, auth};
use crate::model::*;

#[derive(OpenApi)]
#[openapi(
    info(title = "Ullage API", version = "0.1.0"),
    paths(
        auth::login, auth::logout, auth::me,
        api::sim_clock, api::sim_step, api::sim_reset,
        api::inventory, api::site_inventory,
        api::best_buy, api::rack_prices, api::rack_price_history, api::update_rack_price,
        api::dispatch_board, api::evaluate,
        api::list_loads, api::create_load, api::suggest_loads, api::get_load, api::update_load, api::advance_load,
        api::products, api::sites, api::terminals, api::trucks,
    ),
    components(schemas(
        Problem, LoginRequest, User, TimeWindow, SimClock, StepLog, SimStepRequest, SimResetRequest,
        ProductRef, Product, SiteRef, Site, Tank, TerminalRef, SupplierRef, Terminal, Contract, Compartment, Shift,
        TruckRef, Truck, ReorderWindow, InventoryRow, InventoryResponse, LevelPoint, RunoutWhy, TankDetail,
        SiteInventory, FreightWhy, BuyOption, BestBuyResponse, RackPrice, RackPricePatch, PriceHistoryResponse,
        CompartmentInput, DropInput, LoadCreate, LoadPatch, AdvanceRequest, EvaluateRequest, Load, LoadEvent,
        LoadDetail, LoadPage, Lane, DispatchBoard, Issue, Evaluation, Severity, ProductCode, LoadStatus,
    ))
)]
pub struct ApiDoc;
