use std::{path::PathBuf, sync::Arc};

use anyhow::{Result, bail};
use axum::{
    Router,
    http::{HeaderValue, StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use chrono::Utc;
use mstack_hub::{
    MIGRATIONS, env,
    hub::{Hub, catalog_write, http::spawn_health_checker},
    kit::{
        auth::Auth,
        db::{self, Db},
        events,
        mcp::{self, SessionMode},
        members::{self, Role},
        skills,
        spa::{self, SpaAuthConfig},
    },
    router,
};
use serde::Deserialize;

const USAGE: &str = "usage: mstack-hub [serve | --migrate
                   | invite create <editor|admin> [label]
                   | member add <iss> <sub> <editor|admin> [label]
                   | bundle assign <iss> <sub> <bundle-slug> [label]
                   | seed <seed.json>]";

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();

    if matches!(args.as_slice(), [] | ["serve"]) {
        mcp::init_tracing("mstack_hub=info,warn");
    }

    let data_dir = PathBuf::from(env("MSTACK_DATA_DIR", "./data"));
    let Some(db) = db::open(MIGRATIONS).await? else {
        return Ok(());
    };

    match args.as_slice() {
        [] | ["serve"] => serve(db, data_dir).await,
        ["invite", "create", role] => create_invite(&db, role, "").await,
        ["invite", "create", role, label] => create_invite(&db, role, label).await,
        ["member", "add", iss, sub, role] => add_member(&db, iss, sub, role, "").await,
        ["member", "add", iss, sub, role, label] => add_member(&db, iss, sub, role, label).await,
        ["bundle", "assign", iss, sub, bundle] => assign_bundle(&db, iss, sub, bundle, "").await,
        ["bundle", "assign", iss, sub, bundle, label] => {
            assign_bundle(&db, iss, sub, bundle, label).await
        }
        ["seed", file] => {
            let payload: SeedFile = serde_json::from_str(&std::fs::read_to_string(file)?)?;
            let (apps, bundles) = seed(&db, payload).await?;
            println!("seeded {apps} apps and {bundles} bundles");
            Ok(())
        }
        _ => bail!(USAGE),
    }
}

async fn serve(db: Db, data_dir: PathBuf) -> Result<()> {
    let base_url = env("MSTACK_URL", "http://localhost:3080")
        .trim_end_matches('/')
        .to_string();
    let issuers: Vec<String> = env(
        "AUTH_ISSUERS",
        &env("AUTH_ISSUER", "http://localhost:3081/api/auth"),
    )
    .split(',')
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty())
    .collect();
    let host = env("HOST", "127.0.0.1");
    let port = env("PORT", "3080");
    let skills_dir = env("MSTACK_SKILLS_DIR", "./skills");
    let internal_secret = env("MSTACK_HUB_SECRET", "");

    let catalog = skills::load(&skills_dir)?;
    if let Some(ref c) = catalog {
        tracing::info!(count = c.skills().len(), dir = %skills_dir, "loaded MCP skills");
    }

    let http = mcp::http_client()?;

    // Zero-PII first-boot bootstrap: mint one 24h admin invite token into `<data_dir>/bootstrap-invite.txt` (0600).
    let bootstrap_file = data_dir.join("bootstrap-invite.txt");
    {
        let mut tx = catalog_write(&db).await?;
        let conn = &mut *tx;
        if members::count_admins(conn).await? > 0 {
            let _ = std::fs::remove_file(&bootstrap_file);
        } else {
            let open_admin = members::list_open_invites(conn)
                .await?
                .into_iter()
                .any(|i| i.role == Role::Admin);
            if !open_admin {
                let (info, token) =
                    members::create_invite(conn, Role::Admin, "Bootstrap admin", 24, "bootstrap")
                        .await?;
                write_secret_file(&bootstrap_file, &token)?;
                tracing::info!(
                    invite_id = %info.id,
                    expires_at = %info.expires_at,
                    path = %bootstrap_file.display(),
                    "no admin configured; wrote one-time bootstrap admin invite file"
                );
            }
        }
        tx.commit().await?;
    }

    if let (Ok(url), Ok(secret)) = (
        std::env::var("MSTACK_EVENT_URL"),
        std::env::var("MSTACK_EVENT_SECRET"),
    ) && !url.is_empty()
    {
        events::spawn_worker(db.clone(), http.clone(), url, secret);
    }

    spawn_health_checker(db.clone())?;

    let mode = match env("MSTACK_SESSION_MODE", "stateless").as_str() {
        "stateful" => SessionMode::Stateful,
        _ => SessionMode::Stateless,
    };

    let hub = Hub {
        db,
        base_url: base_url.clone(),
        internal_secret,
        skills: catalog,
    };
    let org_name = env("MSTACK_HUB_ORG_NAME", "mstack Hub");
    let auth = Auth::new(&org_name, &base_url, issuers.clone(), http.clone());
    let mut app = router(hub, auth, mode)?;

    if let Some(first_issuer) = issuers.first() {
        let web_client_id = std::env::var("MSTACK_HUB_WEB_CLIENT_ID")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| std::env::var("MSTACK_WEB_CLIENT_ID").ok());
        let spa_auth = SpaAuthConfig::from_issuer_entry(
            &org_name,
            &base_url,
            first_issuer,
            web_client_id,
            http,
        );
        app = app.merge(spa::auth_router(spa_auth));
    }

    let theme_css = std::env::var("MSTACK_HUB_THEME_CSS")
        .ok()
        .or_else(|| std::env::var("MSTACK_THEME_CSS").ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    app = app.merge(spa::theme_router(theme_css));

    let hub_config_file = std::env::var("MSTACK_HUB_CONFIG_FILE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    app = app.merge(hub_config_router(hub_config_file));

    let web_dir = PathBuf::from(env("MSTACK_WEB_DIR", "./web/dist"));
    if let Some(spa_routes) = spa::router_if_present(&web_dir) {
        tracing::info!(dir = %web_dir.display(), "serving embedded mstack-hub Vite SPA");
        app = app.merge(spa_routes);
    }

    mcp::serve(&host, &port, app).await
}

async fn create_invite(db: &Db, role: &str, label: &str) -> Result<()> {
    let Some(role) = Role::parse(role) else {
        bail!("role must be 'editor' or 'admin'");
    };
    let mut tx = catalog_write(db).await?;
    let conn = &mut *tx;
    let (info, token) = members::create_invite(conn, role, label, 24, "cli").await?;
    tx.commit().await?;
    println!("invite id: {}", info.id);
    println!("role:      {}", info.role.as_str());
    println!("expires:   {}", info.expires_at);
    println!("token:     {token}");
    println!("redeem once with MCP tool: invite_redeem {{ \"token\": \"{token}\" }}");
    Ok(())
}

async fn add_member(db: &Db, iss: &str, sub: &str, role: &str, label: &str) -> Result<()> {
    let Some(role) = Role::parse(role) else {
        bail!("role must be 'editor' or 'admin'");
    };
    let mut tx = catalog_write(db).await?;
    let conn = &mut *tx;
    members::upsert_member(conn, iss, sub, role, label, "cli").await?;
    tx.commit().await?;
    println!("added {} ({}) as {}", sub, iss, role.as_str());
    Ok(())
}

async fn assign_bundle(db: &Db, iss: &str, sub: &str, bundle: &str, label: &str) -> Result<()> {
    let mut tx = catalog_write(db).await?;
    let conn = &mut *tx;
    let iss = iss.trim_end_matches('/');
    let now = Utc::now().to_rfc3339();
    sqlx::query(
        "INSERT INTO user_bundles (iss, sub, bundle_slug, label, created_at) \
         VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
    )
    .bind(iss)
    .bind(sub)
    .bind(bundle)
    .bind(label)
    .bind(&now)
    .execute(&mut *conn)
    .await?;
    tx.commit().await?;
    println!("assigned bundle '{bundle}' to {sub} ({iss})");
    Ok(())
}

#[derive(Deserialize)]
struct SeedFile {
    #[serde(default)]
    apps: Vec<SeedApp>,
    #[serde(default)]
    bundles: Vec<SeedBundle>,
}

#[derive(Deserialize)]
struct SeedApp {
    slug: String,
    name: String,
    #[serde(default)]
    tagline: String,
    kind: String,
    #[serde(default = "default_public")]
    visibility: String,
    #[serde(default = "default_live")]
    status: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    health_url: String,
    #[serde(default)]
    mcp_resource: String,
    #[serde(default)]
    repo_url: String,
    #[serde(default)]
    usage_md: String,
    #[serde(default)]
    roles: Vec<String>,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Deserialize)]
struct SeedBundle {
    slug: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    apps: Vec<SeedBundleApp>,
}

#[derive(Deserialize)]
struct SeedBundleApp {
    app_slug: String,
    role: String,
}

fn default_public() -> String {
    "public".into()
}

fn default_live() -> String {
    "live".into()
}

async fn seed(db: &Db, file: SeedFile) -> Result<(usize, usize)> {
    let mut tx = catalog_write(db).await?;
    let conn = &mut *tx;
    let now = Utc::now().to_rfc3339();
    let app_count = file.apps.len();
    let bundle_count = file.bundles.len();

    for app in &file.apps {
        sqlx::query(
            "INSERT INTO apps (
                    slug, name, tagline, kind, visibility, status, url, health_url,
                    mcp_resource, repo_url, usage_md, roles, tags, owner_sub,
                    created_at, updated_at, review_since
                 ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, 'seed', $14, $14, CASE WHEN $6 = 'live' THEN $14 END)
                 ON CONFLICT (slug) DO UPDATE SET
                    name = excluded.name,
                    tagline = excluded.tagline,
                    kind = excluded.kind,
                    visibility = excluded.visibility,
                    review_since = CASE WHEN apps.status != 'live' AND excluded.status = 'live' THEN excluded.updated_at ELSE apps.review_since END,
                    status = excluded.status,
                    url = excluded.url,
                    health_url = excluded.health_url,
                    mcp_resource = excluded.mcp_resource,
                    repo_url = excluded.repo_url,
                    usage_md = excluded.usage_md,
                    roles = excluded.roles,
                    tags = excluded.tags,
                    updated_at = excluded.updated_at",
        )
        .bind(&app.slug)
        .bind(&app.name)
        .bind(&app.tagline)
        .bind(&app.kind)
        .bind(&app.visibility)
        .bind(&app.status)
        .bind(&app.url)
        .bind(&app.health_url)
        .bind(app.mcp_resource.trim_end_matches('/'))
        .bind(&app.repo_url)
        .bind(&app.usage_md)
        .bind(&app.roles)
        .bind(&app.tags)
        .bind(&now)
        .execute(&mut *conn)
        .await?;
    }

    for b in &file.bundles {
        sqlx::query(
            "INSERT INTO bundles (slug, name, description, updated_at) VALUES ($1, $2, $3, $4) \
                 ON CONFLICT (slug) DO UPDATE SET name = excluded.name, description = excluded.description, updated_at = excluded.updated_at",
        )
        .bind(&b.slug)
        .bind(&b.name)
        .bind(&b.description)
        .bind(&now)
        .execute(&mut *conn)
        .await?;
        sqlx::query("DELETE FROM bundle_apps WHERE bundle_slug = $1")
            .bind(&b.slug)
            .execute(&mut *conn)
            .await?;
        for m in &b.apps {
            sqlx::query(
                "INSERT INTO bundle_apps (bundle_slug, app_slug, role) VALUES ($1, $2, $3)",
            )
            .bind(&b.slug)
            .bind(&m.app_slug)
            .bind(&m.role)
            .execute(&mut *conn)
            .await?;
        }
    }
    tx.commit().await?;

    Ok((app_count, bundle_count))
}

fn hub_config_router(path: Option<PathBuf>) -> Router {
    let path = Arc::new(path);
    Router::new().route(
        "/hub-config.json",
        get(move || {
            let path = Arc::clone(&path);
            async move {
                let body = path
                    .as_deref()
                    .and_then(|p| std::fs::read_to_string(p).ok())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "{}".to_string());
                (
                    StatusCode::OK,
                    [
                        (
                            header::CONTENT_TYPE,
                            HeaderValue::from_static("application/json; charset=utf-8"),
                        ),
                        (header::CACHE_CONTROL, HeaderValue::from_static("no-cache")),
                    ],
                    body,
                )
                    .into_response()
            }
        }),
    )
}

fn write_secret_file(path: &std::path::Path, contents: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    #[cfg(unix)]
    {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        writeln!(f, "{contents}")?;
    }
    #[cfg(not(unix))]
    {
        std::fs::write(path, format!("{contents}\n"))?;
    }
    Ok(())
}
