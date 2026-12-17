pub mod hub;
pub mod kit;

use anyhow::Result;
use axum::{Router, routing::get};
use serde_json::json;

use crate::{
    hub::Hub,
    kit::{
        auth::Auth,
        events,
        mcp::{self, SessionMode},
        members,
    },
};

pub const MIGRATIONS: &[&str] = &[
    events::MIGRATION_SQL,
    members::MIGRATION_SQL,
    hub::MIGRATION_SQL,
    hub::MIGRATION_USAGE_SQL,
    hub::MIGRATION_OWNERS_SQL,
    "ALTER TABLE members ADD COLUMN suspended INTEGER NOT NULL DEFAULT 0;",
];

/// Single-tenant HTTP + MCP router:
/// `/mcp`, `/health`, `/.well-known/oauth-protected-resource/mcp`,
/// and secret-guarded `/internal/role` + `/internal/resources` for `mstack-auth`.
pub fn router(hub: Hub, auth: Auth, mode: SessionMode) -> Result<Router> {
    let base_url = hub.base_url.clone();
    let mcp_hub = hub.clone();
    let mcp_routes = mcp::mcp_router(&base_url, auth, mode, move || Ok(mcp_hub.clone()))?;
    let internal = hub::http::internal_router(hub);

    let hostname = std::fs::read_to_string("/etc/hostname")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "local".into());

    Ok(Router::new()
        .route(
            "/health",
            get(move || {
                let hostname = hostname.clone();
                async move { axum::Json(json!({ "ok": true, "host": hostname })) }
            }),
        )
        .merge(internal)
        .merge(mcp_routes))
}

pub fn env(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.into())
}
