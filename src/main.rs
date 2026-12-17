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
    hub::{Hub, http::spawn_health_checker},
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

const USAGE: &str = "usage: mstack-hub [serve | migrate
                   | invite create <editor|admin> [label]
                   | member add <iss> <sub> <editor|admin> [label]
                   | bundle assign <iss> <sub> <bundle-slug> [label]
                   | owner bind <slug> <iss> <sub>
                   | seed <seed.json>
                   | backup <dest.db>]";

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();

    if matches!(args.as_slice(), [] | ["serve"]) {
        mcp::init_tracing("mstack_hub=info,warn");
    }

    let data_dir = PathBuf::from(env("MSTACK_DATA_DIR", "./data"));
    let db = Db::open(&data_dir.join("hub.db").to_string_lossy()).await?;
    db.migrate(MIGRATIONS).await?;

    match args.as_slice() {
        [] | ["serve"] => serve(db, data_dir).await,
        ["migrate"] => Ok(()),
        ["invite", "create", role] => create_invite(&db, role, "").await,
        ["invite", "create", role, label] => create_invite(&db, role, label).await,
        ["member", "add", iss, sub, role] => add_member(&db, iss, sub, role, "").await,
        ["member", "add", iss, sub, role, label] => add_member(&db, iss, sub, role, label).await,
        ["bundle", "assign", iss, sub, bundle] => assign_bundle(&db, iss, sub, bundle, "").await,
        ["bundle", "assign", iss, sub, bundle, label] => {
            assign_bundle(&db, iss, sub, bundle, label).await
        }
        ["owner", "bind", slug, iss, sub] => {
            let changed = db.connect()?.execute(
                "UPDATE apps SET owner_iss = ?2 WHERE slug = ?1 AND owner_iss = '' AND owner_sub = ?3 \
                 AND EXISTS (SELECT 1 FROM members WHERE iss = ?2 AND sub = ?3)",
                (*slug, iss.trim_end_matches('/'), *sub),
            ).await?;
            if changed != 1 {
                bail!("No matching legacy owner and member found");
            }
            Ok(())
        }
        ["seed", file] => {
            let payload: SeedFile = serde_json::from_str(&std::fs::read_to_string(file)?)?;
            let (apps, bundles) = seed(&db, payload).await?;
            println!("seeded {apps} apps and {bundles} bundles");
            Ok(())
        }
        ["backup", dest] => {
            let bytes = db.backup_to(std::path::Path::new(dest)).await?;
            println!("backup written to {dest} ({bytes} bytes)");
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
        let conn = db.connect()?;
        if members::count_admins(&conn).await? > 0 {
            let _ = std::fs::remove_file(&bootstrap_file);
        } else {
            let open_admin = members::list_open_invites(&conn)
                .await?
                .into_iter()
                .any(|i| i.role == Role::Admin);
            if !open_admin {
                let (info, token) =
                    members::create_invite(&conn, Role::Admin, "Bootstrap admin", 24, "bootstrap")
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
    }

    if let (Ok(url), Ok(secret)) = (
        std::env::var("MSTACK_EVENT_URL"),
        std::env::var("MSTACK_EVENT_SECRET"),
    ) && !url.is_empty()
    {
        events::spawn_worker(db.clone(), http.clone(), url, secret);
    }

    if let Some(backup_cfg) = db::BackupConfig::from_env(data_dir.join("backups"), "hub") {
        db.spawn_backup_worker(backup_cfg);
    }

    spawn_health_checker(db.clone(), http.clone());

    let mode = match env("MSTACK_SESSION_MODE", "stateless").as_str() {
        "stateful" => SessionMode::Stateful,
        _ => SessionMode::Stateless,
    };

    let hub = Hub {
        db,
        base_url: base_url.clone(),
        data_dir,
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
    let conn = db.connect()?;
    let (info, token) = members::create_invite(&conn, role, label, 24, "cli").await?;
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
    let conn = db.connect()?;
    members::upsert_member(&conn, iss, sub, role, label, "cli").await?;
    println!("added {} ({}) as {}", sub, iss, role.as_str());
    Ok(())
}

async fn assign_bundle(db: &Db, iss: &str, sub: &str, bundle: &str, label: &str) -> Result<()> {
    let conn = db.connect()?;
    let iss = iss.trim_end_matches('/');
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR IGNORE INTO user_bundles (iss, sub, bundle_slug, label, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5)",
        (iss, sub, bundle, label, now.as_str()),
    )
    .await?;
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
    let conn = db.connect()?;
    let now = Utc::now().to_rfc3339();
    let app_count = file.apps.len();
    let bundle_count = file.bundles.len();

    db::transaction(&conn, anyhow::Error::from, || async {
        for app in &file.apps {
            let roles_json = serde_json::to_string(&app.roles).unwrap_or_else(|_| "[]".into());
            let tags_json = serde_json::to_string(&app.tags).unwrap_or_else(|_| "[]".into());
            conn.execute(
                "INSERT INTO apps (
                    slug, name, tagline, kind, visibility, status, url, health_url,
                    mcp_resource, repo_url, usage_md, roles_json, tags_json, owner_sub,
                    created_at, updated_at, review_since
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'seed', ?14, ?14, CASE WHEN ?6 = 'live' THEN ?14 END)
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
                    roles_json = excluded.roles_json,
                    tags_json = excluded.tags_json,
                    updated_at = excluded.updated_at",
                (
                    app.slug.as_str(),
                    app.name.as_str(),
                    app.tagline.as_str(),
                    app.kind.as_str(),
                    app.visibility.as_str(),
                    app.status.as_str(),
                    app.url.as_str(),
                    app.health_url.as_str(),
                    app.mcp_resource.trim_end_matches('/'),
                    app.repo_url.as_str(),
                    app.usage_md.as_str(),
                    roles_json.as_str(),
                    tags_json.as_str(),
                    now.as_str(),
                ),
            )
            .await?;
        }

        for b in &file.bundles {
            conn.execute(
                "INSERT INTO bundles (slug, name, description, updated_at) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (slug) DO UPDATE SET name = excluded.name, description = excluded.description, updated_at = excluded.updated_at",
                (
                    b.slug.as_str(),
                    b.name.as_str(),
                    b.description.as_str(),
                    now.as_str(),
                ),
            )
            .await?;
            conn.execute("DELETE FROM bundle_apps WHERE bundle_slug = ?1", [b.slug.as_str()])
                .await?;
            for m in &b.apps {
                conn.execute(
                    "INSERT INTO bundle_apps (bundle_slug, app_slug, role) VALUES (?1, ?2, ?3)",
                    (b.slug.as_str(), m.app_slug.as_str(), m.role.as_str()),
                )
                .await?;
            }
        }
        Ok(())
    })
    .await?;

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
