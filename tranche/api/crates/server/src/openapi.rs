//! The utoipa-generated OpenAPI document. `tests/contract.rs` compares it to the frozen
//! `handoff/arch/openapi.yaml`.

use utoipa::openapi::security::{ApiKey, ApiKeyValue, SecurityScheme};
use utoipa::{Modify, OpenApi};

use crate::dto::*;
use crate::{auth, classes, companies, explain, imports, ledger, modeling, stakeholders};

struct SessionCookie;

impl Modify for SessionCookie {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let c = openapi.components.get_or_insert_with(Default::default);
        c.add_security_scheme("sessionCookie", SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(crate::auth::COOKIE))));
    }
}

#[derive(OpenApi)]
#[openapi(
    info(title = "Tranche API", version = "1.0.0", description = "Self-hosted cap table, round modeler and exit waterfall."),
    servers((url = "/api", description = "Same origin as the web app.")),
    security(("sessionCookie" = [])),
    modifiers(&SessionCookie),
    tags(
        (name = "Auth"), (name = "Companies"), (name = "Cap table"), (name = "Ledger"), (name = "Stakeholders"),
        (name = "Share classes"), (name = "Modeling"), (name = "Explain"), (name = "Import")
    ),
    paths(
        auth::status, auth::login, auth::logout, auth::me,
        companies::list, companies::create, companies::demo, companies::get, companies::update, companies::delete, companies::cap_table,
        ledger::list, ledger::create, ledger::validate, ledger::export_csv, ledger::get, ledger::correct, ledger::void, ledger::grants, ledger::safes,
        stakeholders::list, stakeholders::create, stakeholders::get, stakeholders::update, stakeholders::delete,
        classes::list, classes::create, classes::update, classes::delete,
        modeling::list, modeling::create, modeling::get, modeling::save, modeling::delete, modeling::get_waterfall,
        explain::explain,
        imports::upload, imports::validate, imports::commit, imports::undo,
    ),
    components(schemas(
        UuidSchema, ShareCount, SignedShareCount, Money, Price, Ratio, SignedRatio, Currency, TransactionType, StakeholderKind, ShareClassKind,
        Participation, OptionsTreatment, UserRef, NamedRef, PageMeta, Problem, FieldError, TxRef, AuthStatus, LoginRequest, User, Company,
        CompanyCreate, CompanyUpdate, CompanyPage, CapTable, CapTableHolderRow, Holding, HolderGroup, CapTableGroupRow, CapTableClassRow, PoolStats,
        TxCommon, TransactionInput, IssueSharesInput, GrantOptionsInput, ExerciseInput, TransferInput, CancelInput, IssueSafeInput, ConvertInput,
        AuthorizePoolInput, Transaction, TransactionDetail, TransactionPage, TransactionWriteResult, CorrectionRequest, CorrectionResult, VoidRequest,
        ValidateRequest, ValidateResult, VestingPoint, Grant, GrantPage, Safe, SafePage, StakeholderInput, StakeholderUpdate, Stakeholder,
        StakeholderPage, StakeholderDetail, ShareClassTerms, ShareClassCreate, ShareClassUpdate, ShareClass, ShareClassPage, RoundInputs, RoundResult,
        ScenarioSummary, Scenario, ScenarioCreate, ScenarioUpdate, ScenarioPage, Waterfall, WaterfallTakes, Breakpoint, ExplainTrace, ExplainStep,
        ExplainInput, ExplainSource, ImportField, ImportUpload, ImportValidateRequest, ImportValidation, ImportCommitResult, ImportUndoResult,
    ))
)]
pub struct ApiDoc;
