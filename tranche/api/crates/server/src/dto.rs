//! Wire types: one Rust type per `components.schemas` entry of `handoff/arch/openapi.yaml`.
//! Field names are camelCase on the wire; the contract test compares them to the frozen spec.

#![allow(clippy::large_enum_variant)]

use serde::{Deserialize, Serialize};
use serde_json::Value;
use utoipa::ToSchema;

// ------------------------------------------------------------------ primitives

/// UUIDv7 string.
#[derive(ToSchema)]
#[schema(as = Uuid, value_type = String, format = Uuid)]
pub struct UuidSchema(pub String);
/// Share count, 0 ≤ n ≤ 2^53−1.
#[derive(ToSchema)]
pub struct ShareCount(pub i64);
/// Signed share count.
#[derive(ToSchema)]
pub struct SignedShareCount(pub i64);
/// Non-negative amount, ≤ 2 dp.
#[derive(ToSchema)]
pub struct Money(pub String);
/// Price per share, ≤ 6 dp (outputs always 6 dp).
#[derive(ToSchema)]
pub struct Price(pub String);
/// Decimal fraction or multiple; ownership outputs are 10 dp.
#[derive(ToSchema)]
pub struct Ratio(pub String);
/// Signed fraction.
#[derive(ToSchema)]
pub struct SignedRatio(pub String);
/// ISO 4217 code.
#[derive(ToSchema)]
pub struct Currency(pub String);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TransactionType {
    IssueShares,
    GrantOptions,
    Exercise,
    Transfer,
    Cancel,
    IssueSafe,
    Convert,
    AuthorizePool,
}

impl TransactionType {
    pub const ALL: [&'static str; 8] = ["issue_shares", "grant_options", "exercise", "transfer", "cancel", "issue_safe", "convert", "authorize_pool"];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum StakeholderKind {
    Founder,
    Employee,
    Advisor,
    Investor,
    Entity,
}

impl StakeholderKind {
    pub const ALL: [&'static str; 5] = ["founder", "employee", "advisor", "investor", "entity"];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShareClassKind {
    Common,
    Preferred,
    OptionPool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Participation {
    None,
    Full,
    Capped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum OptionsTreatment {
    #[default]
    AllOutstanding,
    VestedOnly,
    Exclude,
}

impl OptionsTreatment {
    pub fn as_str(self) -> &'static str {
        match self {
            OptionsTreatment::AllOutstanding => "all_outstanding",
            OptionsTreatment::VestedOnly => "vested_only",
            OptionsTreatment::Exclude => "exclude",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum HolderGroup {
    Founders,
    EmployeesAdvisors,
    Investors,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WaterfallTakes {
    Preference,
    Converts,
    Participates,
    Capped,
    Common,
    Options,
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImportField {
    Seq,
    Date,
    Type,
    Stakeholder,
    StakeholderExternalId,
    StakeholderType,
    Counterparty,
    CounterpartyExternalId,
    ShareClass,
    Quantity,
    PricePerShare,
    Amount,
    GrantRef,
    SafeRef,
    StrikePrice,
    VestingStart,
    VestingMonths,
    CliffMonths,
    VestingFrequency,
    ExpirationDate,
    OptionType,
    ValuationCap,
    Discount,
    ConversionPrice,
    Reason,
    ReturnToPool,
    CertificateId,
    Ref,
    Status,
    VoidReason,
    Note,
}

// ------------------------------------------------------------------ common objects

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct UserRef {
    pub id: uuid::Uuid,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NamedRef {
    pub id: uuid::Uuid,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PageMeta {
    pub next_cursor: Option<String>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Problem {
    #[serde(rename = "type")]
    pub type_: String,
    pub title: String,
    pub status: u16,
    pub detail: Option<String>,
    pub instance: Option<String>,
    pub code: String,
    pub request_id: String,
    #[schema(value_type = Object)]
    pub params: Option<Value>,
    pub errors: Option<Vec<FieldError>>,
    pub dependents: Option<Vec<TxRef>>,
    pub current_version: Option<i64>,
    pub new_transactions: Option<Vec<TxRef>>,
    pub retry_after_seconds: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FieldError {
    pub pointer: String,
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Object)]
    pub params: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seq: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transaction_id: Option<uuid::Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<String>,
}

impl FieldError {
    pub fn new(pointer: &str, code: &str, message: impl Into<String>, params: Value) -> Self {
        let params = match params {
            Value::Object(m) if m.is_empty() => None,
            Value::Null => None,
            v => Some(v),
        };
        FieldError {
            pointer: pointer.to_string(),
            code: code.to_string(),
            message: message.into(),
            params,
            seq: None,
            transaction_id: None,
            line: None,
            column: None,
            severity: None,
        }
    }
    pub fn is_warning(&self) -> bool {
        self.severity.as_deref() == Some("warning")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TxRef {
    pub transaction_id: uuid::Uuid,
    pub seq: i64,
    #[serde(rename = "type")]
    pub type_: String,
    pub effective_date: chrono::NaiveDate,
}

// ------------------------------------------------------------------ auth

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    pub setup_required: bool,
    pub instance_host: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: uuid::Uuid,
    pub username: String,
    pub display_name: String,
    pub role: String,
}

// ------------------------------------------------------------------ companies

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Company {
    pub id: uuid::Uuid,
    pub name: String,
    pub slug: String,
    pub currency: String,
    pub incorporation_date: Option<chrono::NaiveDate>,
    pub ledger_version: i64,
    pub data_version: i64,
    pub currency_locked: bool,
    pub stakeholder_count: i64,
    pub last_tx_date: Option<chrono::NaiveDate>,
    pub fd_shares: i64,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CommonClassInput {
    pub authorized: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OptionPoolInput {
    pub name: Option<String>,
    pub reserved_shares: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CompanyCreate {
    pub name: String,
    pub currency: Option<String>,
    pub incorporation_date: Option<chrono::NaiveDate>,
    pub common_class: Option<CommonClassInput>,
    pub option_pool: Option<OptionPoolInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CompanyUpdate {
    pub name: Option<String>,
    pub currency: Option<String>,
    pub incorporation_date: Option<Option<chrono::NaiveDate>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CompanyPage {
    pub items: Vec<Company>,
    pub next_cursor: Option<String>,
    pub total: i64,
}

// ------------------------------------------------------------------ cap table

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CapTableTotals {
    pub outstanding_shares: i64,
    pub options_outstanding: i64,
    pub pool_available: i64,
    pub fully_diluted_shares: i64,
    pub safe_estimate_shares: i64,
    pub safe_principal: String,
    pub liquidation_preference: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LastPricedRound {
    pub price_per_share: String,
    pub share_class_id: uuid::Uuid,
    pub class_name: String,
    pub effective_date: chrono::NaiveDate,
    pub transaction_id: uuid::Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TimelineEvent {
    pub date: chrono::NaiveDate,
    pub count: i64,
    pub cumulative_count: i64,
    pub major_labels: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    pub first_tx_date: Option<chrono::NaiveDate>,
    pub events: Vec<TimelineEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CapTable {
    pub company_id: uuid::Uuid,
    pub as_of: chrono::NaiveDate,
    pub ledger_version: i64,
    pub data_version: i64,
    pub computed_at: chrono::DateTime<chrono::Utc>,
    pub engine_version: String,
    pub totals: CapTableTotals,
    pub last_priced_round: Option<LastPricedRound>,
    pub stakeholders: Vec<CapTableHolderRow>,
    pub groups: Vec<CapTableGroupRow>,
    pub classes: Vec<CapTableClassRow>,
    pub pools: Vec<PoolStats>,
    pub timeline: Timeline,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HolderOptions {
    pub outstanding: i64,
    pub vested: i64,
    pub unvested: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CapTableHolderRow {
    pub stakeholder_id: uuid::Uuid,
    pub name: String,
    pub kind: String,
    pub group: String,
    pub holdings: Vec<Holding>,
    pub options: HolderOptions,
    pub os_shares: i64,
    pub fd_shares: i64,
    pub os_pct: String,
    pub fd_pct: String,
    pub safe_principal: String,
    pub safe_estimate_shares: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Holding {
    pub share_class_id: uuid::Uuid,
    pub shares: i64,
    pub as_converted_shares: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CapTableGroupRow {
    pub group: String,
    pub os_shares: i64,
    pub fd_shares: i64,
    pub os_pct: String,
    pub fd_pct: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CapTableClassRow {
    pub share_class_id: uuid::Uuid,
    pub name: String,
    pub kind: String,
    pub seniority: Option<i32>,
    pub authorized: i64,
    pub issued: i64,
    pub as_converted_shares: i64,
    pub options_outstanding: i64,
    pub pool_available: i64,
    pub fd_shares: i64,
    pub fd_pct: String,
    pub os_pct: String,
    pub liquidation_preference: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PoolStats {
    pub share_class_id: uuid::Uuid,
    pub name: String,
    pub reserved: i64,
    pub granted: i64,
    pub exercised: i64,
    pub cancelled_returned: i64,
    pub outstanding: i64,
    pub available: i64,
    pub fd_pct: String,
}

// ------------------------------------------------------------------ transaction inputs

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TxCommon {
    #[serde(rename = "type")]
    pub type_: TransactionType,
    pub effective_date: chrono::NaiveDate,
    pub note: Option<String>,
    pub document_ref: Option<String>,
}

/// Discriminated by `type`; the same shape is returned as `Transaction.input`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum TransactionInput {
    IssueShares(IssueSharesInput),
    GrantOptions(GrantOptionsInput),
    Exercise(ExerciseInput),
    Transfer(TransferInput),
    Cancel(CancelInput),
    IssueSafe(IssueSafeInput),
    Convert(ConvertInput),
    AuthorizePool(AuthorizePoolInput),
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IssueSharesInput {
    #[serde(rename = "type")]
    pub type_: TransactionType,
    pub effective_date: chrono::NaiveDate,
    pub note: Option<String>,
    pub document_ref: Option<String>,
    pub stakeholder_id: uuid::Uuid,
    pub share_class_id: uuid::Uuid,
    pub quantity: i64,
    pub price_per_share: Option<String>,
    pub certificate_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GrantOptionsInput {
    #[serde(rename = "type")]
    pub type_: TransactionType,
    pub effective_date: chrono::NaiveDate,
    pub note: Option<String>,
    pub document_ref: Option<String>,
    pub stakeholder_id: uuid::Uuid,
    pub pool_class_id: uuid::Uuid,
    pub quantity: i64,
    pub option_type: Option<String>,
    pub strike_price: String,
    pub vesting_start_date: chrono::NaiveDate,
    pub vesting_months: i32,
    pub cliff_months: i32,
    pub vesting_frequency: String,
    pub expiration_date: Option<chrono::NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExerciseInput {
    #[serde(rename = "type")]
    pub type_: TransactionType,
    pub effective_date: chrono::NaiveDate,
    pub note: Option<String>,
    pub document_ref: Option<String>,
    pub grant_id: uuid::Uuid,
    pub quantity: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TransferInput {
    #[serde(rename = "type")]
    pub type_: TransactionType,
    pub effective_date: chrono::NaiveDate,
    pub note: Option<String>,
    pub document_ref: Option<String>,
    pub from_stakeholder_id: uuid::Uuid,
    pub to_stakeholder_id: uuid::Uuid,
    pub share_class_id: uuid::Uuid,
    pub quantity: i64,
    pub price_per_share: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CancelInput {
    #[serde(rename = "type")]
    pub type_: TransactionType,
    pub effective_date: chrono::NaiveDate,
    pub note: Option<String>,
    pub document_ref: Option<String>,
    pub target: String,
    pub grant_id: Option<uuid::Uuid>,
    pub stakeholder_id: Option<uuid::Uuid>,
    pub share_class_id: Option<uuid::Uuid>,
    pub quantity: i64,
    pub return_to_pool: Option<bool>,
    pub reason: String,
    pub repurchase_price_per_share: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IssueSafeInput {
    #[serde(rename = "type")]
    pub type_: TransactionType,
    pub effective_date: chrono::NaiveDate,
    pub note: Option<String>,
    pub document_ref: Option<String>,
    pub stakeholder_id: uuid::Uuid,
    pub principal: String,
    pub safe_type: Option<String>,
    pub valuation_cap: Option<String>,
    pub discount: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConvertInput {
    #[serde(rename = "type")]
    pub type_: TransactionType,
    pub effective_date: chrono::NaiveDate,
    pub note: Option<String>,
    pub document_ref: Option<String>,
    pub safe_id: uuid::Uuid,
    pub share_class_id: uuid::Uuid,
    pub round_price_per_share: String,
    pub company_capitalization: Option<i64>,
    pub shares_override: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuthorizePoolInput {
    #[serde(rename = "type")]
    pub type_: TransactionType,
    pub effective_date: chrono::NaiveDate,
    pub note: Option<String>,
    pub document_ref: Option<String>,
    pub pool_class_id: uuid::Uuid,
    pub quantity: i64,
}

// ------------------------------------------------------------------ transactions

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TxDerived {
    pub quantity_delta: i64,
    pub amount: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversion_price: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversion_term: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computed_shares: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shares_issued: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    pub id: uuid::Uuid,
    pub seq: i64,
    #[serde(rename = "type")]
    pub type_: String,
    pub effective_date: chrono::NaiveDate,
    pub status: String,
    #[schema(value_type = TransactionInput)]
    pub input: Value,
    #[schema(value_type = TxDerived)]
    pub derived: Value,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub created_by: UserRef,
    pub replaces_transaction_id: Option<uuid::Uuid>,
    pub replaced_by_transaction_id: Option<uuid::Uuid>,
    pub voided_at: Option<chrono::DateTime<chrono::Utc>>,
    pub voided_by: Option<UserRef>,
    pub void_reason: Option<String>,
    pub import_id: Option<uuid::Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangedField {
    pub field: String,
    #[schema(value_type = Object)]
    pub from: Value,
    #[schema(value_type = Object)]
    pub to: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub transaction_id: uuid::Uuid,
    pub seq: i64,
    pub status: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub created_by: UserRef,
    pub changed_fields: Vec<ChangedField>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TransactionDetail {
    #[serde(flatten)]
    pub transaction: Transaction,
    pub history: Vec<HistoryEntry>,
    pub dependents: Vec<TxRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TransactionPage {
    pub items: Vec<Transaction>,
    pub ledger_version: i64,
    pub next_cursor: Option<String>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TransactionWriteResult {
    pub transaction: Transaction,
    pub ledger_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionRequest {
    pub reason: Option<String>,
    #[schema(value_type = TransactionInput)]
    pub transaction: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CorrectionResult {
    pub voided: Transaction,
    pub created: Transaction,
    pub ledger_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VoidRequest {
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ValidateRequest {
    #[schema(value_type = Object)]
    pub transaction: Value,
    pub replaces_transaction_id: Option<uuid::Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    pub kind: String,
    pub quantity: i64,
    pub as_of: chrono::NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub explain_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VestingPreview {
    pub cliff_date: Option<chrono::NaiveDate>,
    pub cliff_shares: i64,
    pub per_period_shares: i64,
    pub end_date: chrono::NaiveDate,
    pub schedule: Vec<VestingPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct ValidateDerived {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub available: Option<Available>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_company_capitalization: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversion_price: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conversion_term: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computed_shares: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vesting_preview: Option<VestingPreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Impact {
    pub stakeholder_id: uuid::Uuid,
    pub share_class_id: uuid::Uuid,
    pub shares_after: i64,
    pub fd_pct_before: String,
    pub fd_pct_after: String,
    pub delta_pp: String,
    pub pool_available_after: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ValidateResult {
    pub valid: bool,
    pub ledger_version: i64,
    pub errors: Vec<FieldError>,
    pub derived: ValidateDerived,
    pub impact: Option<Impact>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VestingPoint {
    pub date: chrono::NaiveDate,
    pub vested: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GrantVesting {
    pub start_date: chrono::NaiveDate,
    pub months: i32,
    pub cliff_months: i32,
    pub frequency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GrantExercise {
    pub transaction_id: uuid::Uuid,
    pub seq: i64,
    pub date: chrono::NaiveDate,
    pub quantity: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub id: uuid::Uuid,
    pub seq: i64,
    pub stakeholder: NamedRef,
    pub pool_class: NamedRef,
    pub underlying_class: NamedRef,
    pub grant_date: chrono::NaiveDate,
    pub quantity: i64,
    pub strike_price: String,
    pub option_type: String,
    pub vesting: GrantVesting,
    pub expiration_date: chrono::NaiveDate,
    pub vested: i64,
    pub exercised: i64,
    pub cancelled: i64,
    pub outstanding: i64,
    pub exercisable: i64,
    pub unvested: i64,
    pub status: String,
    pub exercises: Vec<GrantExercise>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schedule: Option<Vec<VestingPoint>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GrantPage {
    pub items: Vec<Grant>,
    pub next_cursor: Option<String>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SafeConversion {
    pub transaction_id: uuid::Uuid,
    pub seq: i64,
    pub date: chrono::NaiveDate,
    pub share_class: NamedRef,
    pub conversion_price: String,
    pub shares: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SafeEstimate {
    pub as_of: chrono::NaiveDate,
    pub shares: i64,
    pub ownership: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Safe {
    pub id: uuid::Uuid,
    pub seq: i64,
    pub stakeholder: NamedRef,
    pub issue_date: chrono::NaiveDate,
    pub principal: String,
    pub safe_type: String,
    pub valuation_cap: Option<String>,
    pub discount: Option<String>,
    pub status: String,
    pub conversion: Option<SafeConversion>,
    pub estimate: Option<SafeEstimate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SafePage {
    pub items: Vec<Safe>,
    pub next_cursor: Option<String>,
    pub total: i64,
}

// ------------------------------------------------------------------ stakeholders

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StakeholderInput {
    pub name: String,
    pub kind: StakeholderKind,
    pub email: Option<String>,
    pub external_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StakeholderUpdate {
    pub name: Option<String>,
    pub kind: Option<StakeholderKind>,
    pub email: Option<String>,
    pub external_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Stakeholder {
    pub id: uuid::Uuid,
    pub name: String,
    pub kind: String,
    pub email: Option<String>,
    pub external_id: Option<String>,
    pub has_transactions: bool,
    pub last_activity_date: Option<chrono::NaiveDate>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StakeholderPage {
    pub items: Vec<Stakeholder>,
    pub next_cursor: Option<String>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct IllustrativeValue {
    pub amount: String,
    pub price_per_share: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Lot {
    pub transaction_id: uuid::Uuid,
    pub seq: i64,
    pub date: chrono::NaiveDate,
    #[serde(rename = "type")]
    pub type_: String,
    pub quantity: i64,
    pub price_per_share: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DetailHolding {
    pub share_class: NamedRef,
    pub shares: i64,
    pub cost_basis: String,
    pub lots: Vec<Lot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StakeholderDetail {
    #[serde(flatten)]
    pub stakeholder: Stakeholder,
    pub illustrative_value: Option<IllustrativeValue>,
    pub holdings: Vec<DetailHolding>,
}

// ------------------------------------------------------------------ share classes

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShareClassTerms {
    pub name: Option<String>,
    pub authorized: Option<i64>,
    pub original_issue_price: Option<String>,
    pub seniority: Option<i32>,
    pub liquidation_multiple: Option<String>,
    pub participation: Option<Participation>,
    pub participation_cap_multiple: Option<String>,
    pub conversion_ratio: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShareClassCreate {
    pub name: String,
    pub kind: ShareClassKind,
    pub authorized: Option<i64>,
    pub original_issue_price: Option<String>,
    pub seniority: Option<i32>,
    pub liquidation_multiple: Option<String>,
    pub participation: Option<Participation>,
    pub participation_cap_multiple: Option<String>,
    pub conversion_ratio: Option<String>,
    pub underlying_class_id: Option<uuid::Uuid>,
    pub initial_reserve: Option<i64>,
    pub reserve_date: Option<chrono::NaiveDate>,
}

/// Partial update of a class's terms; send at least one field. Field rules as in `ShareClassTerms`.
///
/// An explicit object (not `allOf: [ShareClassTerms]`), so generated clients get a satisfiable type
/// (contract C-003 #4). `minProperties: 1` is enforced by the handler (422 `required`); utoipa's
/// `min_properties` attribute is not used because utoipa 5.5 emits it as `maxProperties`.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShareClassUpdate {
    pub name: Option<String>,
    pub authorized: Option<i64>,
    pub original_issue_price: Option<String>,
    pub seniority: Option<i32>,
    pub liquidation_multiple: Option<String>,
    pub participation: Option<Participation>,
    pub participation_cap_multiple: Option<String>,
    pub conversion_ratio: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShareClassStats {
    pub issued: i64,
    pub liquidation_preference: String,
    pub used_by_transaction_count: i64,
    pub reserved: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShareClass {
    pub id: uuid::Uuid,
    pub name: String,
    pub kind: String,
    pub underlying_class_id: Option<uuid::Uuid>,
    pub authorized: Option<i64>,
    pub original_issue_price: Option<String>,
    pub seniority: Option<i32>,
    pub liquidation_multiple: Option<String>,
    pub participation: Option<String>,
    pub participation_cap_multiple: Option<String>,
    pub conversion_ratio: Option<String>,
    pub stats: ShareClassStats,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShareClassPage {
    pub items: Vec<ShareClass>,
    pub next_cursor: Option<String>,
    pub total: i64,
}

// ------------------------------------------------------------------ modeling

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundInvestorInput {
    pub row_id: String,
    pub stakeholder_id: Option<uuid::Uuid>,
    pub name: String,
    pub amount: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundNewClass {
    pub name: String,
    pub seniority_mode: String,
    pub liquidation_multiple: String,
    pub participation: String,
    pub participation_cap_multiple: Option<String>,
    pub conversion_ratio: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundPool {
    pub mode: String,
    pub sizing: String,
    pub target_available: Option<String>,
    pub exact_shares: Option<i64>,
    pub pool_class_id: Option<uuid::Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundSafeInclude {
    pub safe_id: uuid::Uuid,
    pub include: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundInputs {
    pub pre_money: String,
    pub investors: Vec<RoundInvestorInput>,
    pub new_class: RoundNewClass,
    pub pool: RoundPool,
    pub safes: Vec<RoundSafeInclude>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundInvestorResult {
    pub row_id: String,
    pub stakeholder_id: Option<uuid::Uuid>,
    pub name: String,
    pub amount: String,
    pub shares: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundSafeResult {
    pub safe_id: uuid::Uuid,
    pub stakeholder_id: uuid::Uuid,
    pub name: String,
    pub principal: String,
    pub cap_price: Option<String>,
    pub discount_price: Option<String>,
    pub conversion_price: String,
    pub term: String,
    pub shares: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundRow {
    pub key: String,
    pub stakeholder_id: Option<uuid::Uuid>,
    pub label: String,
    pub group: String,
    pub is_new: bool,
    pub shares_before: i64,
    pub fd_pct_before: String,
    pub new_shares: i64,
    pub shares_after: i64,
    pub fd_pct_after: String,
    pub delta_pp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundGroup {
    pub group: String,
    pub fd_pct_before: String,
    pub fd_pct_after: String,
    pub delta_pp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RoundResult {
    pub price_per_share: String,
    pub pre_money: String,
    pub post_money: String,
    pub total_raise: String,
    pub fd_pre: i64,
    pub fd_post: i64,
    pub pool_top_up_shares: i64,
    pub post_pool_pct: String,
    pub investors: Vec<RoundInvestorResult>,
    pub safes: Vec<RoundSafeResult>,
    pub rows: Vec<RoundRow>,
    pub groups: Vec<RoundGroup>,
    pub trace: Vec<ExplainStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioSummary {
    pub id: uuid::Uuid,
    pub name: String,
    pub revision: i64,
    pub base_as_of: chrono::NaiveDate,
    pub stale: bool,
    pub pre_money: String,
    pub raise: String,
    pub post_money: String,
    pub price_per_share: Option<String>,
    pub pool_mode: String,
    pub updated_at: chrono::DateTime<chrono::Utc>,
    pub updated_by: UserRef,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Scenario {
    #[serde(flatten)]
    pub summary: ScenarioSummary,
    pub base_ledger_version: i64,
    pub inputs: RoundInputs,
    pub result: Option<RoundResult>,
    pub engine_version: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioCreate {
    pub name: Option<String>,
    pub base_as_of: Option<chrono::NaiveDate>,
    #[schema(value_type = Option<RoundInputs>)]
    pub inputs: Option<Value>,
    pub source_scenario_id: Option<uuid::Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioUpdate {
    pub name: String,
    pub base_as_of: chrono::NaiveDate,
    #[schema(value_type = RoundInputs)]
    pub inputs: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioPage {
    pub items: Vec<ScenarioSummary>,
    pub next_cursor: Option<String>,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WaterfallBasis {
    pub kind: String,
    pub as_of: chrono::NaiveDate,
    pub ledger_version: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario_id: Option<uuid::Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario_name: Option<String>,
    /// Scenario bases only: ledger entries dated on or before the scenario's base date were
    /// recorded or voided after the scenario was saved. The round is re-run from the scenario's
    /// inputs on today's ledger, so a round already recorded in the ledger is modelled twice.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scenario_stale: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WaterfallLine {
    pub class_key: String,
    pub class_name: String,
    pub as_converted_shares: i64,
    pub takes: String,
    pub total: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WaterfallHolder {
    pub key: String,
    pub stakeholder_id: Option<uuid::Uuid>,
    pub name: String,
    pub kind: String,
    pub as_converted_shares: i64,
    pub preference: String,
    pub participation: String,
    pub total: String,
    pub pct_of_proceeds: String,
    pub per_share: Option<String>,
    pub invested: Option<String>,
    pub multiple: Option<String>,
    pub lines: Vec<WaterfallLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WaterfallClass {
    pub key: String,
    pub name: String,
    pub kind: String,
    pub seniority: Option<i32>,
    pub as_converted_shares: i64,
    pub liquidation_preference: String,
    pub takes: String,
    pub payout: String,
    pub conversion_threshold: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Waterfall {
    pub basis: WaterfallBasis,
    pub exit_value: String,
    pub expenses: String,
    pub net_proceeds: String,
    pub options_treatment: OptionsTreatment,
    pub common_value_per_share: String,
    pub total_preference: String,
    pub holders: Vec<WaterfallHolder>,
    pub classes: Vec<WaterfallClass>,
    pub breakpoints: Vec<Breakpoint>,
    pub notes: Vec<String>,
    pub computed_at: chrono::DateTime<chrono::Utc>,
    pub engine_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Breakpoint {
    pub index: i64,
    pub exit_value: String,
    pub net_proceeds: String,
    pub labels: Vec<String>,
    pub class_keys: Vec<String>,
    pub common_value_per_share: String,
    pub payouts: std::collections::BTreeMap<String, String>,
    pub per_class: std::collections::BTreeMap<String, String>,
}

// ------------------------------------------------------------------ explain

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExplainResult {
    pub value: String,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExplainTrace {
    pub explain_id: String,
    pub title: String,
    pub context: String,
    pub result: ExplainResult,
    pub formula: String,
    pub steps: Vec<ExplainStep>,
    pub inputs: Vec<ExplainInput>,
    pub conventions: Vec<String>,
    pub sources: Vec<ExplainSource>,
    pub stale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExplainStep {
    pub id: String,
    pub label: String,
    pub formula: String,
    pub substituted: String,
    pub inputs: Vec<ExplainInput>,
    pub value: String,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExplainInput {
    pub name: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<ExplainSource>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExplainSource {
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seq: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    pub label: String,
}

// ------------------------------------------------------------------ import

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportColumn {
    pub index: i64,
    pub header: String,
    pub samples: Vec<String>,
    pub suggested_field: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DateFormatDetection {
    pub detected: Option<String>,
    pub ambiguous: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportUpload {
    pub import_id: uuid::Uuid,
    pub file_name: String,
    pub size_bytes: i64,
    pub row_count: i64,
    pub columns: Vec<ImportColumn>,
    pub date_format: DateFormatDetection,
    pub expires_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportMapping {
    pub column_index: i64,
    pub field: ImportField,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportValidateRequest {
    pub mapping: Vec<ImportMapping>,
    pub date_format: String,
    pub create_stakeholders: Option<bool>,
    pub create_share_classes: Option<bool>,
    pub import_voided_rows: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub ok_rows: i64,
    pub error_rows: i64,
    pub warning_count: i64,
    pub skipped_rows: i64,
    pub new_stakeholders: Vec<String>,
    pub new_share_classes: Vec<String>,
    pub by_type: std::collections::BTreeMap<String, i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub fd_shares_before: i64,
    pub fd_shares_after: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportValidation {
    pub import_id: uuid::Uuid,
    pub ledger_version: i64,
    pub summary: ImportSummary,
    pub issues: Vec<FieldError>,
    pub preview: ImportPreview,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportCommitResult {
    pub import_id: uuid::Uuid,
    pub created_transactions: i64,
    pub created_stakeholders: i64,
    pub created_share_classes: i64,
    pub first_seq: Option<i64>,
    pub last_seq: Option<i64>,
    pub ledger_version: i64,
    pub committed_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportUndoResult {
    pub import_id: uuid::Uuid,
    pub voided_transactions: i64,
    pub ledger_version: i64,
}

/// Multipart body of `uploadImport` (documentation only).
#[derive(ToSchema)]
pub struct ImportUploadForm {
    #[schema(value_type = String, format = Binary)]
    pub file: Vec<u8>,
}

// ------------------------------------------------------------------ conversions

impl From<tranche_engine::explain::Source> for ExplainSource {
    fn from(s: tranche_engine::explain::Source) -> Self {
        ExplainSource { kind: s.kind, id: s.id, seq: s.seq, field: s.field, label: s.label }
    }
}

impl From<tranche_engine::explain::Input> for ExplainInput {
    fn from(i: tranche_engine::explain::Input) -> Self {
        ExplainInput { name: i.name, value: i.value, step_ref: i.step_ref, source: i.source.map(Into::into) }
    }
}

impl From<tranche_engine::explain::Step> for ExplainStep {
    fn from(s: tranche_engine::explain::Step) -> Self {
        let unit = match s.unit {
            tranche_engine::explain::Unit::Shares => "shares",
            tranche_engine::explain::Unit::Money => "money",
            tranche_engine::explain::Unit::Price => "price",
            tranche_engine::explain::Unit::Ratio => "ratio",
        };
        ExplainStep { id: s.id, label: s.label, formula: s.formula, substituted: s.substituted, inputs: s.inputs.into_iter().map(Into::into).collect(), value: s.value, unit: unit.into() }
    }
}
