//! The route table as implemented: method, path and every status code the handler can
//! return (besides 500). `tests/contract.rs` compares it with handoff/arch/openapi.yaml
//! and also checks the real router serves each entry.
//!
//! Every mutating cookie route lists 403 (the CSRF guard); see handoff/arch/changes.md.

pub struct RouteSpec {
    pub method: &'static str,
    pub path: &'static str,
    pub statuses: &'static [u16],
}

pub const ROUTES: &[RouteSpec] = &[
    RouteSpec {
        method: "GET",
        path: "/api/health",
        statuses: &[200, 503],
    },
    RouteSpec {
        method: "POST",
        path: "/api/auth/login",
        statuses: &[200, 401, 422, 429],
    },
    RouteSpec {
        method: "POST",
        path: "/api/auth/logout",
        statuses: &[204, 403],
    },
    RouteSpec {
        method: "GET",
        path: "/api/auth/me",
        statuses: &[200, 401],
    },
    RouteSpec {
        method: "POST",
        path: "/api/gsi",
        statuses: &[200, 400, 401, 413],
    },
    RouteSpec {
        method: "GET",
        path: "/api/live",
        statuses: &[200, 401],
    },
    RouteSpec {
        method: "GET",
        path: "/api/live/stream",
        statuses: &[200, 401],
    },
    RouteSpec {
        method: "GET",
        path: "/api/matches",
        statuses: &[200, 401, 422],
    },
    RouteSpec {
        method: "GET",
        path: "/api/matches/{id}",
        statuses: &[200, 401, 404],
    },
    RouteSpec {
        method: "DELETE",
        path: "/api/matches/{id}",
        statuses: &[204, 401, 403, 404, 409],
    },
    RouteSpec {
        method: "GET",
        path: "/api/matches/{id}/series",
        statuses: &[200, 401, 404],
    },
    RouteSpec {
        method: "GET",
        path: "/api/matches/{id}/snapshot",
        statuses: &[200, 401, 404, 422],
    },
    RouteSpec {
        method: "GET",
        path: "/api/matches/{id}/moments",
        statuses: &[200, 401, 404],
    },
    RouteSpec {
        method: "GET",
        path: "/api/heroes",
        statuses: &[200, 401],
    },
    RouteSpec {
        method: "GET",
        path: "/api/trends",
        statuses: &[200, 401, 422],
    },
    RouteSpec {
        method: "GET",
        path: "/api/benchmarks",
        statuses: &[200, 401],
    },
    RouteSpec {
        method: "GET",
        path: "/api/setup/gsi-config",
        statuses: &[200, 401],
    },
    RouteSpec {
        method: "POST",
        path: "/api/setup/gsi-token/rotate",
        statuses: &[200, 401, 403],
    },
    RouteSpec {
        method: "GET",
        path: "/api/setup/connection",
        statuses: &[200, 401],
    },
    RouteSpec {
        method: "GET",
        path: "/api/setup/thresholds",
        statuses: &[200, 401],
    },
    RouteSpec {
        method: "PUT",
        path: "/api/setup/thresholds",
        statuses: &[200, 401, 403, 422],
    },
    RouteSpec {
        method: "GET",
        path: "/api/simulator",
        statuses: &[200, 401],
    },
    RouteSpec {
        method: "PATCH",
        path: "/api/simulator",
        statuses: &[200, 401, 403, 409, 422],
    },
    RouteSpec {
        method: "POST",
        path: "/api/simulator/start",
        statuses: &[200, 401, 403, 409, 422],
    },
    RouteSpec {
        method: "POST",
        path: "/api/simulator/stop",
        statuses: &[200, 401, 403],
    },
];
