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
    // Keep invite revocation atomic for Hub, CLI and rolling upgrades. Legacy
    // invites lack an issuer, so invalidate those conservatively by subject.
    "-- backward-compatible
    ALTER TABLE invites ADD COLUMN created_by_iss TEXT;
    DELETE FROM invites i WHERE redeemed_at IS NULL AND created_by NOT IN ('cli','bootstrap')
        AND NOT EXISTS (SELECT 1 FROM members m WHERE m.sub=i.created_by AND m.role='admin' AND NOT m.suspended);
    CREATE FUNCTION cancel_member_invites() RETURNS trigger LANGUAGE plpgsql AS $$
    BEGIN
        IF TG_OP='DELETE' OR NEW.suspended OR NEW.role <> 'admin' THEN
            DELETE FROM invites WHERE created_by=OLD.sub AND redeemed_at IS NULL
                AND (created_by_iss=OLD.iss OR created_by_iss IS NULL);
        END IF;
        RETURN NULL;
    END $$;
    CREATE TRIGGER cancel_member_invites AFTER DELETE OR UPDATE OF role, suspended ON members
        FOR EACH ROW EXECUTE FUNCTION cancel_member_invites();",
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
