//! utoipa-generated OpenAPI document (checked against handoff/arch/openapi.yaml by tests/contract.rs).

use utoipa::OpenApi;

use crate::routes::{auth, classes, items, sessions, settings, students};

#[derive(OpenApi)]
#[openapi(
    info(title = "Cairn API", version = "1.0.0"),
    paths(
        auth::login,
        auth::logout,
        auth::me,
        classes::list_classes,
        classes::class_overview,
        students::get_student,
        students::put_goal,
        students::start_intervention,
        students::end_intervention,
        sessions::create_session,
        sessions::get_session,
        sessions::submit_response,
        sessions::get_trace,
        sessions::simulate,
        items::list_items,
        items::histogram,
        items::get_item,
        items::list_templates,
        items::generate,
        settings::get_settings,
        settings::put_settings,
        settings::preview,
    )
)]
pub struct ApiDoc;

pub fn spec_json() -> String {
    ApiDoc::openapi().to_pretty_json().unwrap_or_default()
}
