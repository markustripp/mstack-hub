use std::time::Duration;

use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;

use crate::{
    hub::{Hub, effective_role_for_resource, list_live_mcp_resources, record_app_usage},
    kit::db::Db,
};

const SECRET_HEADER: &str = "x-mstack-hub-secret";

#[derive(Deserialize)]
struct RoleQuery {
    iss: String,
    sub: String,
    resource: String,
}

/// Internal HTTP routes called by `mstack-auth` over the private Uncloud mesh.
/// Guarded by `MSTACK_HUB_SECRET` (returns 503 if no secret is configured).
pub fn internal_router(hub: Hub) -> Router {
    Router::new()
        .route("/internal/role", get(internal_role))
        .route("/internal/resources", get(internal_resources))
        .with_state(hub)
}

fn check_secret(headers: &HeaderMap, expected: &str) -> Option<Response> {
    if expected.is_empty() {
        return Some(
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({ "error": "internal_bridge_disabled" })),
            )
                .into_response(),
        );
    }
    let got = headers
        .get(SECRET_HEADER)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if constant_time_eq(got.as_bytes(), expected.as_bytes()) {
        None
    } else {
        Some(
            (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "invalid_hub_secret" })),
            )
                .into_response(),
        )
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

async fn internal_role(
    State(hub): State<Hub>,
    headers: HeaderMap,
    Query(q): Query<RoleQuery>,
) -> Response {
    if let Some(resp) = check_secret(&headers, &hub.internal_secret) {
        return resp;
    }
    let conn = match hub.db.connect() {
        Ok(c) => c,
        Err(error) => {
            tracing::error!(%error, "db connect failed");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "db" })),
            )
                .into_response();
        }
    };
    match effective_role_for_resource(&conn, &q.iss, &q.sub, &q.resource).await {
        Ok((app, role)) => {
            if let (Some(app_slug), Some(_)) = (&app, &role)
                && let Err(error) = record_app_usage(&conn, app_slug).await
            {
                tracing::warn!(app = %app_slug, %error, "failed to record app usage");
            }
            Json(json!({ "app": app, "role": role })).into_response()
        }
        Err(error) => {
            tracing::error!(%error, "role lookup failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "lookup" })),
            )
                .into_response()
        }
    }
}

async fn internal_resources(State(hub): State<Hub>, headers: HeaderMap) -> Response {
    if let Some(resp) = check_secret(&headers, &hub.internal_secret) {
        return resp;
    }
    let conn = match hub.db.connect() {
        Ok(c) => c,
        Err(error) => {
            tracing::error!(%error, "db connect failed");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "db" })),
            )
                .into_response();
        }
    };
    match list_live_mcp_resources(&conn).await {
        Ok(resources) => Json(json!({ "resources": resources })).into_response(),
        Err(error) => {
            tracing::error!(%error, "resources lookup failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "lookup" })),
            )
                .into_response()
        }
    }
}

/// Only probe live endpoints reviewed by a Hub admin. Never follow redirects.
pub fn spawn_health_checker(db: Db) -> anyhow::Result<()> {
    let http = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(3))
        .build()?;
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            if let Err(error) = check_all_apps(&db, &http).await {
                tracing::warn!(%error, "health check pass failed");
            }
        }
    });
    Ok(())
}

async fn check_all_apps(db: &Db, http: &reqwest::Client) -> anyhow::Result<()> {
    let conn = db.connect()?;
    let mut rows = conn
        .query(
            "SELECT slug, health_url FROM apps WHERE health_url != '' AND status = 'live'",
            (),
        )
        .await?;
    let mut targets = Vec::new();
    while let Some(row) = rows.next().await? {
        let slug: String = row.get(0)?;
        let url: String = row.get(1)?;
        targets.push((slug, url));
    }
    drop(rows);

    let mut pending = targets.into_iter();
    let mut checks = tokio::task::JoinSet::new();
    loop {
        for (slug, url) in pending.by_ref().take(8 - checks.len()) {
            let request = http.get(&url);
            checks.spawn(async move {
                let up = request.send().await.is_ok_and(|r| r.status().is_success());
                (slug, url, if up { "up" } else { "down" })
            });
        }
        let Some(result) = checks.join_next().await else {
            break;
        };
        let (slug, url, status) = result?;
        conn.execute(
            "UPDATE apps SET health_status = ?1, health_checked_at = ?2
             WHERE slug = ?3 AND health_url = ?4 AND status = 'live'",
            (status, Utc::now().to_rfc3339(), slug, url),
        )
        .await?;
    }
    Ok(())
}

#[tokio::test]
async fn health_checks_only_touch_live_apps() -> anyhow::Result<()> {
    let (db, dir) = super::tests::test_db().await;
    let conn = db.connect()?;
    for status in ["draft", "live", "deprecated"] {
        conn.execute(
            "INSERT INTO apps (slug, name, kind, visibility, status, health_url, created_at, updated_at)
             VALUES (?1, 'Test', 'mcp', 'private', ?1, 'http://localhost/health', '', '')",
            [status],
        ).await?;
    }
    let http = reqwest::Client::builder().https_only(true).build()?;
    check_all_apps(&db, &http).await?;
    let mut rows = conn
        .query(
            "SELECT slug FROM apps WHERE health_checked_at IS NOT NULL",
            (),
        )
        .await?;
    assert_eq!(rows.next().await?.unwrap().get::<String>(0)?, "live");
    assert!(rows.next().await?.is_none());
    std::fs::remove_dir_all(dir)?;
    Ok(())
}
