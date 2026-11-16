//! utoipa-generated OpenAPI document; `tests/contract.rs` compares it with handoff/arch/openapi.yaml.

use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{Modify, OpenApi};

use crate::{alerts, auth, devices, fleet, ingest, monitors, patches, runs, scripts};

struct Security;

impl Modify for Security {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "cookieAuth",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(crate::auth::SESSION_COOKIE))),
        );
        components.add_security_scheme(
            "deviceToken",
            SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).build()),
        );
    }
}

#[derive(OpenApi)]
#[openapi(
    info(title = "Muster API", version = "1.0.0",
         description = "Open-source RMM console API (fleet, alerts, automation, patch rollouts)."),
    security(("cookieAuth" = [])),
    modifiers(&Security),
    paths(
        auth::login, auth::logout, auth::me,
        fleet::snapshot, fleet::stream,
        devices::list_clients, devices::list_devices, devices::get_device, devices::get_samples,
        alerts::list, alerts::detail, alerts::ack, alerts::resolve, alerts::reopen,
        monitors::list, monitors::create, monitors::update,
        scripts::list, scripts::create, scripts::update,
        runs::list, runs::create, runs::detail, runs::output,
        patches::list_patches, patches::list_rollouts, patches::create_rollout, patches::get_rollout,
        patches::update_thresholds, patches::start, patches::pause, patches::resume, patches::cancel,
        ingest::checkin_handler,
    )
)]
pub struct ApiDoc;

pub fn json() -> String {
    ApiDoc::openapi().to_pretty_json().unwrap_or_default()
}
