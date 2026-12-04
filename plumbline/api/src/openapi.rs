//! utoipa-generated OpenAPI document. `tests/contract.rs` compares it with `openapi.yaml`
//! (the frozen contract): paths, methods, status codes, schema names and required fields.

use utoipa::openapi::security::{ApiKey, ApiKeyValue, SecurityScheme};
use utoipa::openapi::{ObjectBuilder, RefOr, Schema, Type};
use utoipa::{IntoResponses, Modify, OpenApi};

use crate::error::Problem;
use crate::http;

#[derive(IntoResponses)]
#[response(status = 400, description = "Malformed JSON, wrong types or bad query parameters.", content_type = "application/problem+json")]
#[allow(dead_code)]
pub struct R400(#[to_schema] Problem);

#[derive(IntoResponses)]
#[response(status = 401, description = "No valid session (or wrong email/password on login).", content_type = "application/problem+json")]
#[allow(dead_code)]
pub struct R401(#[to_schema] Problem);

#[derive(IntoResponses)]
#[response(status = 403, description = "Origin check failed on an unsafe method.", content_type = "application/problem+json")]
#[allow(dead_code)]
pub struct R403(#[to_schema] Problem);

#[derive(IntoResponses)]
#[response(status = 404, description = "No such resource (or access code).", content_type = "application/problem+json")]
#[allow(dead_code)]
pub struct R404(#[to_schema] Problem);

#[derive(IntoResponses)]
#[response(
    status = 409,
    description = "State conflict. Codes: version-conflict, item-locked, invalid-transition, form-published, form-not-published, sitting-started, sitting-full, candidate-exists, sitting-not-open, attempt-not-started, attempt-closed, attempt-submitted.",
    content_type = "application/problem+json"
)]
#[allow(dead_code)]
pub struct R409(#[to_schema] Problem);

#[derive(IntoResponses)]
#[response(status = 422, description = "Well-formed but invalid input; `errors` lists the fields (or `violations` for publish-blocked).", content_type = "application/problem+json")]
#[allow(dead_code)]
pub struct R422(#[to_schema] Problem);

#[derive(IntoResponses)]
#[response(status = 429, description = "Rate limit hit (Retry-After header).", content_type = "application/problem+json")]
#[allow(dead_code)]
pub struct R429(#[to_schema] Problem);

struct Extras;

impl Modify for Extras {
    fn modify(&self, api: &mut utoipa::openapi::OpenApi) {
        let comps = api.components.get_or_insert_with(Default::default);
        comps.add_security_scheme("staffSession", SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new("pl_session"))));
        comps.add_security_scheme("attemptSession", SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new("pl_attempt"))));
        let prim = |t: Type, fmt: Option<&str>, nullable: bool| -> RefOr<Schema> {
            let mut b = ObjectBuilder::new();
            b = if nullable {
                b.schema_type(utoipa::openapi::schema::SchemaType::from_iter([t, Type::Null]))
            } else {
                b.schema_type(t)
            };
            if let Some(f) = fmt {
                b = b.format(Some(utoipa::openapi::SchemaFormat::Custom(f.to_string())));
            }
            RefOr::T(Schema::Object(b.build()))
        };
        comps.schemas.insert("Id".into(), prim(Type::Integer, Some("int64"), false));
        comps.schemas.insert("Timestamp".into(), prim(Type::String, Some("date-time"), false));
        comps.schemas.insert("NullableTimestamp".into(), prim(Type::String, Some("date-time"), true));
        comps.schemas.insert("NullableNumber".into(), prim(Type::Number, None, true));
    }
}

#[derive(OpenApi)]
#[openapi(
    info(title = "Plumbline API", version = "1.0.0", license(name = "MIT", url = "https://opensource.org/license/mit")),
    paths(
        http::health,
        http::auth::login,
        http::auth::logout,
        http::auth::me,
        http::items::blueprint,
        http::items::list_items,
        http::items::create_item,
        http::items::get_item,
        http::items::update_item,
        http::items::transition_item,
        http::items::item_stats,
        http::forms::list_forms,
        http::forms::create_form,
        http::forms::evaluate_draft,
        http::forms::assemble_draft,
        http::forms::get_form,
        http::forms::update_form,
        http::forms::publish_form,
        http::results::form_results,
        http::results::result_item,
        http::sittings::list_sittings,
        http::sittings::create_sitting,
        http::sittings::get_sitting,
        http::sittings::update_sitting,
        http::sittings::add_candidate,
        http::sittings::remove_candidate,
        http::sittings::simulate_sitting,
        http::delivery::redeem,
        http::delivery::get_attempt,
        http::delivery::start_attempt,
        http::delivery::save_response,
        http::delivery::submit_attempt,
    ),
    components(schemas(
        crate::error::Problem,
        crate::engine::types::OptionLabel,
        crate::engine::types::ItemStatus,
        crate::engine::types::FlagCode,
        crate::engine::types::Stat,
        crate::engine::types::ExplainTrace,
        crate::engine::evaluate::Violation,
        crate::engine::evaluate::Evaluation,
        crate::engine::assemble::AssembleResult,
        http::items::CognitiveLevel,
        http::items::ItemContent,
        http::items::ItemSummary,
        http::items::Item,
        http::forms::FormStatus,
        http::forms::FormSummary,
        http::forms::Form,
        http::forms::VersionOnly,
        http::forms::EvaluateRequest,
        http::forms::AssembleRequest,
        http::sittings::AttemptStatus,
        http::sittings::SittingFields,
        http::sittings::SittingSummary,
        http::sittings::Sitting,
        http::sittings::Candidate,
        http::delivery::ResponseSave,
    )),
    modifiers(&Extras),
    tags(
        (name = "auth", description = "Staff sign-in and session."),
        (name = "program", description = "Blueprint (domains, weights, targets)."),
        (name = "items", description = "Item bank, review workflow, per-item statistics."),
        (name = "forms", description = "Drafts, live evaluation, auto-fill, publishing."),
        (name = "sittings", description = "Windows, rosters, access codes, demo simulator."),
        (name = "delivery", description = "Candidate player. Attempt cookie only; answer keys are never returned."),
        (name = "results", description = "Score distribution and item analysis of published forms."),
        (name = "ops", description = "Health check for compose and the load balancer."),
    ),
    security(("staffSession" = []))
)]
pub struct ApiDoc;
