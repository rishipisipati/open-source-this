//! utoipa-generated OpenAPI document (compared with the frozen contract by tests/api/contract.rs).

use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{Modify, OpenApi};

use crate::routes::*;

struct Security;

impl Modify for Security {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let c = openapi.components.get_or_insert_with(Default::default);
        c.add_security_scheme("cookieAuth", SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new("coffer_session"))));
        c.add_security_scheme("agentToken", SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).build()));
    }
}

#[derive(OpenApi)]
#[openapi(
    info(title = "Coffer API", version = "1.0.0"),
    servers((url = "/api")),
    security(("cookieAuth" = [])),
    modifiers(&Security),
    paths(
        meta::get_meta, meta::login, meta::logout, meta::get_session, meta::list_principals,
        policy::list_sources, policy::scan_source, policy::get_label_rules, policy::update_label_rules,
        items::get_item, items::rename_item, items::list_children, items::preview_item, items::download_item,
        items::upload_files, items::create_folder, items::trash_items, items::set_item_label,
        access::get_item_access, access::create_link, access::revoke_link, access::create_grant, access::delete_grant,
        access::open_share_link,
        reach::get_reach_summary, reach::get_reach_trace, reach::preview_reach_change,
        agents::search, agents::list_agents, agents::create_agent, agents::query_as_agent, agents::agent_search,
        agents::list_receipts, agents::get_receipt,
        audit_log::list_audit_events,
    ),
    components(schemas(crate::dto::Change, crate::dto::RulePatch, crate::dto::LabelTotals, crate::dto::Block, crate::dto::BlockCount))
)]
pub struct ApiDoc;

pub fn spec_json() -> String {
    ApiDoc::openapi().to_pretty_json().unwrap_or_default()
}
