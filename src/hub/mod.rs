use std::{
    collections::{BTreeSet, HashMap},
    path::PathBuf,
    sync::Arc,
};

use ::http::request::Parts;
use anyhow::Result;
use chrono::{Duration, Utc};
use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    handler::server::{
        common::Extension,
        skill_catalog::SkillCatalog,
        wrapper::{Json, Parameters},
    },
    model::*,
    service::RequestContext,
    tool, tool_handler, tool_router,
};
use serde_json::json;
use turso::Connection;
use uuid::Uuid;

use crate::hub::types::*;
use crate::kit::{
    audit::{AccessKind, ApprovalMode, ToolCall},
    auth::{self, Caller},
    db::{self, Db},
    events,
    mcp::{internal, refused},
    members::{self, MemberUpdate, Role},
};

const SERVICE_NAME: &str = "mstack-hub";

pub mod http;
pub mod types;

pub const MIGRATION_SQL: &str = "
CREATE TABLE IF NOT EXISTS apps (
    slug TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    tagline TEXT NOT NULL DEFAULT '',
    kind TEXT NOT NULL CHECK (kind IN ('mcp', 'webapp', 'claude-app', 'external-mcp')),
    visibility TEXT NOT NULL CHECK (visibility IN ('private', 'public')),
    status TEXT NOT NULL CHECK (status IN ('draft', 'live', 'deprecated')),
    url TEXT NOT NULL DEFAULT '',
    health_url TEXT NOT NULL DEFAULT '',
    mcp_resource TEXT NOT NULL DEFAULT '',
    repo_url TEXT NOT NULL DEFAULT '',
    usage_md TEXT NOT NULL DEFAULT '',
    roles_json TEXT NOT NULL DEFAULT '[]',
    tags_json TEXT NOT NULL DEFAULT '[]',
    owner_sub TEXT NOT NULL DEFAULT '',
    health_status TEXT NOT NULL DEFAULT 'unknown',
    health_checked_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_apps_visibility ON apps (visibility, status);
CREATE INDEX IF NOT EXISTS idx_apps_mcp_resource ON apps (mcp_resource);

CREATE TABLE IF NOT EXISTS bundles (
    slug TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS bundle_apps (
    bundle_slug TEXT NOT NULL,
    app_slug TEXT NOT NULL,
    role TEXT NOT NULL,
    PRIMARY KEY (bundle_slug, app_slug)
);

CREATE TABLE IF NOT EXISTS user_bundles (
    iss TEXT NOT NULL,
    sub TEXT NOT NULL,
    bundle_slug TEXT NOT NULL,
    label TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    PRIMARY KEY (iss, sub, bundle_slug)
);
CREATE INDEX IF NOT EXISTS idx_user_bundles_user ON user_bundles (iss, sub);

CREATE TABLE IF NOT EXISTS grants (
    iss TEXT NOT NULL,
    sub TEXT NOT NULL,
    app_slug TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT '',
    effect TEXT NOT NULL CHECK (effect IN ('allow', 'deny')),
    label TEXT NOT NULL DEFAULT '',
    expires_at TEXT,
    created_at TEXT NOT NULL,
    created_by TEXT NOT NULL,
    PRIMARY KEY (iss, sub, app_slug)
);
CREATE INDEX IF NOT EXISTS idx_grants_user ON grants (iss, sub);

CREATE TABLE IF NOT EXISTS access_requests (
    id TEXT PRIMARY KEY,
    iss TEXT NOT NULL,
    sub TEXT NOT NULL,
    requester_label TEXT NOT NULL DEFAULT '',
    app_slug TEXT NOT NULL,
    requested_role TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL CHECK (status IN ('pending', 'approved', 'denied')),
    resolved_by TEXT,
    resolved_at TEXT,
    resolution_note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_access_requests_status ON access_requests (status, created_at DESC);

CREATE TABLE IF NOT EXISTS invite_bundles (
    invite_id TEXT NOT NULL,
    bundle_slug TEXT NOT NULL,
    PRIMARY KEY (invite_id, bundle_slug)
);
";

pub const MIGRATION_USAGE_SQL: &str = "
ALTER TABLE apps ADD COLUMN usage_count INTEGER NOT NULL DEFAULT 0;
ALTER TABLE apps ADD COLUMN last_used_at TEXT;
";

// Legacy subjects cannot identify an issuer on their own. Bind them explicitly via the CLI.
pub const MIGRATION_OWNERS_SQL: &str = "
ALTER TABLE apps ADD COLUMN owner_iss TEXT NOT NULL DEFAULT '';
ALTER TABLE apps ADD COLUMN review_since TEXT;
UPDATE apps SET review_since = updated_at WHERE status = 'live';
UPDATE access_requests SET status = 'denied', resolution_note = 'App or member no longer exists'
WHERE status = 'pending' AND (app_slug NOT IN (SELECT slug FROM apps)
    OR NOT EXISTS (SELECT 1 FROM members m WHERE m.iss = access_requests.iss AND m.sub = access_requests.sub));
";

impl AppRecord {
    fn owned_by(&self, caller: &Caller) -> bool {
        self.has_owner(&caller.iss, &caller.sub)
    }

    fn has_owner(&self, iss: &str, sub: &str) -> bool {
        !iss.is_empty() && !sub.is_empty() && self.owner_iss == iss && self.owner_sub == sub
    }

    fn owner_admin(&self, iss: &str, sub: &str) -> bool {
        self.kind != "external-mcp" && self.has_owner(iss, sub)
    }

    fn visible_to(&self, caller: &Caller, is_admin: bool) -> bool {
        self.visibility == "public" || self.owned_by(caller) || is_admin
    }

    fn private_owner(&self, caller: &Caller) -> bool {
        self.visibility == "private" && self.owned_by(caller)
    }
}

const VALID_KINDS: [&str; 4] = ["mcp", "webapp", "claude-app", "external-mcp"];
const VALID_VISIBILITIES: [&str; 2] = ["private", "public"];
const VALID_STATUSES: [&str; 3] = ["draft", "live", "deprecated"];

#[derive(Clone)]
pub struct Hub {
    pub db: Db,
    pub base_url: String,
    pub data_dir: PathBuf,
    pub internal_secret: String,
    pub skills: Option<Arc<SkillCatalog>>,
}

struct Access<'a> {
    caller: &'a Caller,
    role: Option<Role>,
    call: ToolCall,
}

impl Access<'_> {
    fn with_target(mut self, target_id: impl Into<String>) -> Self {
        self.call.set_target(target_id);
        self
    }

    fn with_approval(mut self, mode: ApprovalMode) -> Self {
        self.call = self.call.with_approval(mode);
        self
    }

    fn require(&self, role: Role, action: &str) -> Result<(), ErrorData> {
        if self.role >= Some(role) {
            return Ok(());
        }
        let who = match role {
            Role::Editor => "hub members",
            Role::Admin => "hub admins",
        };
        Err(self.call.deny(&format!(
            "Only {who} can {action}. Redeem a one-time invite token via invite_redeem."
        )))
    }

    fn is_admin(&self) -> bool {
        self.role == Some(Role::Admin)
    }

    async fn run<T, F>(self, fut: F) -> Result<T, ErrorData>
    where
        F: std::future::Future<Output = Result<T, ErrorData>>,
    {
        self.call.run(fut).await
    }
}

#[tool_handler]
impl ServerHandler for Hub {
    fn get_info(&self) -> ServerConfig {
        let caps = if self.skills.is_some() {
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .enable_skills_with_directory_read()
                .build()
        } else {
            ServerCapabilities::builder().enable_tools().build()
        };
        ServerConfig::new(caps)
            .with_server_info(Implementation::new("mstack-hub", env!("CARGO_PKG_VERSION")))
            .with_instructions(
                "mstack Hub: single-tenant internal app catalog, role bundles, zero-PII onboarding, \
                 and access requests for your company's MCP services, web apps, Claude apps, and \
                 external SaaS MCPs. Read the shipped MCP skills (catalog, access, builder). \
                 New users start by calling invite_redeem with their one-time invite token, \
                 then call my_setup or apps_list.",
            )
    }

    async fn list_skills(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListSkillsResult, ErrorData> {
        Ok(self
            .skills
            .as_ref()
            .map_or_else(ListSkillsResult::default, |s| s.list_skills()))
    }

    async fn get_skill(
        &self,
        request: GetSkillRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<GetSkillResult, ErrorData> {
        self.skills
            .as_ref()
            .ok_or_else(|| ErrorData::resource_not_found(request.uri.clone(), None))?
            .get_skill(&request.uri)
    }

    async fn read_resource_directory(
        &self,
        request: ReadResourceDirectoryRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceDirectoryResult, ErrorData> {
        self.skills
            .as_ref()
            .ok_or_else(|| ErrorData::resource_not_found(request.uri.clone(), None))?
            .read_resource_directory(&request.uri)
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let items = self
            .skills
            .as_ref()
            .map_or_else(Vec::new, |s| s.resources());
        Ok(ListResourcesResult::with_all_items(items))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        self.skills
            .as_ref()
            .and_then(|s| s.read_resource(&request.uri))
            .map(Into::into)
            .ok_or_else(|| ErrorData::resource_not_found(request.uri, None))
    }
}

#[tool_router]
impl Hub {
    #[tool(
        description = "List all public company apps plus your own private drafts, including live health status and your effective role for each app.",
        annotations(read_only_hint = true)
    )]
    async fn apps_list(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<AppsListParams>,
    ) -> Result<Json<AppsList>, ErrorData> {
        let access = self.access(&parts, "apps_list", AccessKind::Read).await?;
        access.require(Role::Editor, "list apps")?;
        let (caller, is_admin) = (access.caller, access.is_admin());
        access
            .run(async {
                let conn = self.db.connect().map_err(internal)?;
                let records = load_all_apps(&conn).await.map_err(internal)?;
                let role_map = effective_roles_for_user(&conn, &records, &caller.iss, &caller.sub)
                    .await
                    .map_err(internal)?;

                let vis_filter = params.visibility.as_deref().map(str::trim);
                let kind_filter = params.kind.as_deref().map(str::trim);
                let tag_filter = params.tag.as_deref().map(|t| t.trim().to_ascii_lowercase());

                let mut apps = Vec::new();
                for app in records {
                    if !app.visible_to(caller, is_admin) {
                        continue;
                    }
                    if let Some(v) = vis_filter
                        && !v.is_empty()
                        && app.visibility != v
                    {
                        continue;
                    }
                    if let Some(k) = kind_filter
                        && !k.is_empty()
                        && app.kind != k
                    {
                        continue;
                    }
                    if let Some(ref tag) = tag_filter
                        && !tag.is_empty()
                        && !app.tags.iter().any(|t| t.to_ascii_lowercase() == *tag)
                    {
                        continue;
                    }
                    let my_role = role_map.get(&app.slug).cloned();
                    let has_access = my_role.is_some();
                    apps.push(AppSummary {
                        slug: app.slug,
                        name: app.name,
                        tagline: app.tagline,
                        kind: app.kind,
                        visibility: app.visibility,
                        status: app.status,
                        url: app.url,
                        mcp_resource: app.mcp_resource,
                        roles: app.roles,
                        tags: app.tags,
                        owner_sub: app.owner_sub,
                        owner_iss: app.owner_iss,
                        review_since: app.review_since,
                        health_status: app.health_status,
                        health_checked_at: app.health_checked_at,
                        usage_count: app.usage_count,
                        last_used_at: app.last_used_at,
                        my_role,
                        has_access,
                    });
                }
                Ok(Json(AppsList { apps }))
            })
            .await
    }

    #[tool(
        description = "Get full details for one app: usage_md documentation, roles, live health, your effective role, and ready-to-copy MCP install commands.",
        annotations(read_only_hint = true)
    )]
    async fn app_get(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<SlugParams>,
    ) -> Result<Json<AppDetail>, ErrorData> {
        let access = self
            .access(&parts, "app_get", AccessKind::Read)
            .await?
            .with_target(&params.slug);
        access.require(Role::Editor, "view apps")?;
        let (caller, is_admin) = (access.caller, access.is_admin());
        access
            .run(async {
                let conn = self.db.connect().map_err(internal)?;
                let Some(mut app) = load_app(&conn, &params.slug).await.map_err(internal)? else {
                    return Err(refused(format!("App '{}' not found.", params.slug)));
                };
                if !app.visible_to(caller, is_admin) {
                    return Err(refused(format!("App '{}' not found.", params.slug)));
                }
                let my_role = effective_role(&conn, &caller.iss, &caller.sub, &app.slug)
                    .await
                    .map_err(internal)?;
                app.has_access = my_role.is_some();
                app.my_role = my_role;
                let install_commands = build_install_commands(&app);
                Ok(Json(AppDetail {
                    app,
                    install_commands,
                }))
            })
            .await
    }

    #[tool(
        description = "Create or update an app in the catalog. Members can create/update their own private drafts; admins can create or update any app including public apps."
    )]
    async fn app_upsert(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<AppUpsertParams>,
    ) -> Result<Json<AppRecord>, ErrorData> {
        let access = self
            .access(&parts, "app_upsert", AccessKind::Write)
            .await?
            .with_target(&params.slug);
        access.require(Role::Editor, "register apps")?;
        let (caller, is_admin) = (access.caller, access.is_admin());
        access
            .run(async {
                let slug = validate_slug(&params.slug)?;
                let name = params.name.trim().to_string();
                if name.is_empty() {
                    return Err(refused("App name cannot be empty."));
                }
                if !VALID_KINDS.contains(&params.kind.as_str()) {
                    return Err(refused(format!(
                        "Invalid kind '{}'. Use one of: {}.",
                        params.kind,
                        VALID_KINDS.join(", ")
                    )));
                }

                let conn = self.db.connect().map_err(internal)?;
                let existing = load_app(&conn, &slug).await.map_err(internal)?;

                let visibility = match params.visibility.as_deref() {
                    Some(v) => {
                        if !VALID_VISIBILITIES.contains(&v) {
                            return Err(refused("Visibility must be 'private' or 'public'."));
                        }
                        if v == "public" && !is_admin {
                            return Err(refused(
                                "Only hub admins can publish apps as 'public'. Save as 'private' first and ask an admin to publish it.",
                            ));
                        }
                        v.to_string()
                    }
                    None => existing
                        .as_ref()
                        .map(|e| e.visibility.clone())
                        .unwrap_or_else(|| "private".into()),
                };

                let status = match params.status.as_deref() {
                    Some(s) => {
                        if !VALID_STATUSES.contains(&s) {
                            return Err(refused(
                                "Status must be 'draft', 'live', or 'deprecated'.",
                            ));
                        }
                        s.to_string()
                    }
                    None => existing
                        .as_ref()
                        .map(|e| e.status.clone())
                        .unwrap_or_else(|| {
                            if visibility == "public" {
                                "live".into()
                            } else {
                                "draft".into()
                            }
                        }),
                };

                let mut roles = normalize_list(params.roles);
                if params.kind != "external-mcp" && !roles.iter().any(|r| r == "admin") {
                    roles.push("admin".into());
                }
                let tags = normalize_list(params.tags);
                let roles_json = serde_json::to_string(&roles).map_err(internal)?;
                let tags_json = serde_json::to_string(&tags).map_err(internal)?;
                let now = Utc::now().to_rfc3339();

                let mcp_resource = params.mcp_resource.trim().trim_end_matches('/').to_string();
                let url = params.url.trim().to_string();
                let health_url = params.health_url.trim().to_string();
                let repo_url = params.repo_url.trim().to_string();
                let tagline = params.tagline.trim().to_string();

                db::transaction(&conn, internal, || async {
                    let current = load_app(&conn, &slug).await.map_err(internal)?;
                    if current.is_none() {
                        require_active_member(&conn, &caller.iss, &caller.sub).await?;
                    }
                    if !is_admin {
                        if visibility == "public" || current.as_ref().is_some_and(|app| !app.private_owner(caller)) {
                            return Err(refused("Only Hub admins can edit public apps or another user's draft."));
                        }
                        // A self-declared URL must never mint an admin token for another service.
                        if status == "live" && !current.as_ref().is_some_and(|app|
                            app.status == "live" && app.mcp_resource == mcp_resource && app.health_url == health_url && app.kind == params.kind) {
                            return Err(refused("Save as a draft. A Hub admin must activate the resource."));
                        }
                    }
                    if status == "live" && params.kind == "mcp" {
                        check_resource(&conn, &slug, &mcp_resource).await?;
                    }
                    conn.execute(
                        "INSERT INTO apps (
                            slug, name, tagline, kind, visibility, status, url, health_url,
                            mcp_resource, repo_url, usage_md, roles_json, tags_json, owner_sub,
                            created_at, updated_at, owner_iss, review_since
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15, ?16, CASE WHEN ?6 = 'live' THEN ?15 END)
                         ON CONFLICT (slug) DO UPDATE SET
                            name = excluded.name,
                            tagline = excluded.tagline,
                            kind = excluded.kind,
                            visibility = excluded.visibility,
                            review_since = CASE WHEN apps.status != 'live' AND excluded.status = 'live' THEN excluded.updated_at ELSE apps.review_since END,
                            status = excluded.status,
                            url = excluded.url,
                            health_status = CASE WHEN apps.health_url = excluded.health_url AND excluded.status = 'live' THEN apps.health_status ELSE 'unknown' END,
                            health_checked_at = CASE WHEN apps.health_url = excluded.health_url AND excluded.status = 'live' THEN apps.health_checked_at END,
                            health_url = excluded.health_url,
                            mcp_resource = excluded.mcp_resource,
                            repo_url = excluded.repo_url,
                            usage_md = excluded.usage_md,
                            roles_json = excluded.roles_json,
                            tags_json = excluded.tags_json,
                            updated_at = excluded.updated_at",
                        (
                            slug.as_str(),
                            name.as_str(),
                            tagline.as_str(),
                            params.kind.as_str(),
                            visibility.as_str(),
                            status.as_str(),
                            url.as_str(),
                            health_url.as_str(),
                            mcp_resource.as_str(),
                            repo_url.as_str(),
                            params.usage_md.as_str(),
                            roles_json.as_str(),
                            tags_json.as_str(),
                            caller.sub.as_str(),
                            now.as_str(),
                            caller.iss.as_str(),
                        ),
                    )
                    .await
                    .map_err(internal)?;
                    members::audit(
                        &conn,
                        &caller.sub,
                        "app_upsert",
                        json!({ "slug": slug, "kind": params.kind, "visibility": visibility, "status": status }),
                    )
                    .await
                    .map_err(internal)?;
                    events::emit(
                        &conn,
                        &self.base_url,
                        "hub.app.upserted",
                        Some(&caller.sub),
                        json!({ "slug": slug, "kind": params.kind, "visibility": visibility, "status": status }),
                    )
                    .await
                    .map_err(internal)?;
                    Ok(())
                })
                .await?;

                let mut app = load_app(&conn, &slug)
                    .await
                    .map_err(internal)?
                    .ok_or_else(|| internal("app disappeared after upsert"))?;
                let my_role = effective_role(&conn, &caller.iss, &caller.sub, &app.slug)
                    .await
                    .map_err(internal)?;
                app.has_access = my_role.is_some();
                app.my_role = my_role;
                Ok(Json(app))
            })
            .await
    }

    #[tool(
        description = "Promote a private draft app to company-wide public visibility (or change visibility/status). Admin only."
    )]
    async fn app_publish(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<AppPublishParams>,
    ) -> Result<Json<AppRecord>, ErrorData> {
        let access = self
            .access(&parts, "app_publish", AccessKind::Admin)
            .await?
            .with_target(&params.slug);
        access.require(Role::Admin, "publish or change app visibility")?;
        let caller = access.caller;
        access
            .run(async {
                if !VALID_VISIBILITIES.contains(&params.visibility.as_str()) {
                    return Err(refused("Visibility must be 'private' or 'public'."));
                }
                if let Some(ref s) = params.status
                    && !VALID_STATUSES.contains(&s.as_str())
                {
                    return Err(refused("Status must be 'draft', 'live', or 'deprecated'."));
                }

                let conn = self.db.connect().map_err(internal)?;
                let Some(existing) = load_app(&conn, &params.slug).await.map_err(internal)? else {
                    return Err(refused(format!("App '{}' not found.", params.slug)));
                };
                let next_status = params.status.unwrap_or_else(|| {
                    if params.visibility == "public" && existing.status == "draft" {
                        "live".into()
                    } else {
                        existing.status.clone()
                    }
                });
                let now = Utc::now().to_rfc3339();

                db::transaction(&conn, internal, || async {
                    if next_status == "live" && existing.kind == "mcp" {
                        check_resource(&conn, &params.slug, &existing.mcp_resource).await?;
                    }
                    let changed = conn.execute(
                        "UPDATE apps SET visibility = ?1, status = ?2, updated_at = ?3, \
                         review_since = CASE WHEN status != 'live' AND ?2 = 'live' THEN ?3 ELSE review_since END WHERE slug = ?4 AND mcp_resource = ?5 AND kind = ?6 AND health_url = ?7",
                        (
                            params.visibility.as_str(),
                            next_status.as_str(),
                            now.as_str(),
                            params.slug.as_str(),
                            existing.mcp_resource.as_str(),
                            existing.kind.as_str(),
                            existing.health_url.as_str(),
                        ),
                    )
                    .await
                    .map_err(internal)?;
                    if changed != 1 { return Err(refused("App changed. Review it before publishing.")); }
                    members::audit(
                        &conn,
                        &caller.sub,
                        "app_publish",
                        json!({ "slug": params.slug, "visibility": params.visibility, "status": next_status }),
                    )
                    .await
                    .map_err(internal)?;
                    events::emit(
                        &conn,
                        &self.base_url,
                        "hub.app.published",
                        Some(&caller.sub),
                        json!({ "slug": params.slug, "visibility": params.visibility, "status": next_status }),
                    )
                    .await
                    .map_err(internal)?;
                    Ok(())
                })
                .await?;

                let mut app = load_app(&conn, &params.slug)
                    .await
                    .map_err(internal)?
                    .ok_or_else(|| internal("app disappeared after publish"))?;
                let my_role = effective_role(&conn, &caller.iss, &caller.sub, &app.slug)
                    .await
                    .map_err(internal)?;
                app.has_access = my_role.is_some();
                app.my_role = my_role;
                Ok(Json(app))
            })
            .await
    }

    #[tool(
        description = "Transfer one app to an active Hub member (iss, sub). Only its current owner or a Hub admin can transfer it. Independent grants and bundles stay in place."
    )]
    async fn app_transfer_ownership(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<TransferOwnershipParams>,
    ) -> Result<Json<OkResult>, ErrorData> {
        let access = self
            .access(&parts, "app_transfer_ownership", AccessKind::Admin)
            .await?
            .with_target(&params.slug);
        access.require(Role::Editor, "transfer ownership")?;
        let (caller, is_admin) = (access.caller, access.is_admin());
        access.run(async {
            let iss = params.iss.as_deref().unwrap_or(&caller.iss).trim_end_matches('/');
            let sub = params.sub.trim();
            let conn = self.db.connect().map_err(internal)?;
            db::transaction(&conn, internal, || async {
                let app = load_app(&conn, &params.slug).await.map_err(internal)?
                    .ok_or_else(|| refused("App not found."))?;
                if !is_admin && !app.owned_by(caller) {
                    return Err(refused("Only the current owner or a Hub admin can transfer this app."));
                }
                require_active_member(&conn, &caller.iss, &caller.sub).await?;
                if app.has_owner(iss, sub) {
                    return Err(refused("This member already owns the app."));
                }
                require_active_member(&conn, iss, sub).await?;
                if app.kind != "external-mcp" && conn.query(
                    "SELECT 1 FROM grants WHERE app_slug=?1 AND iss=?2 AND sub=?3 AND effect='deny' AND (expires_at IS NULL OR expires_at>?4)",
                    (app.slug.as_str(), iss, sub, Utc::now().to_rfc3339()),
                ).await.map_err(internal)?.next().await.map_err(internal)?.is_some() {
                    return Err(refused("Access is denied for this member. A Hub admin must review the denial first."));
                }
                conn.execute(
                    "UPDATE apps SET owner_iss=?1,owner_sub=?2,updated_at=?3 WHERE slug=?4",
                    (iss, sub, Utc::now().to_rfc3339(), app.slug.as_str()),
                ).await.map_err(internal)?;
                members::audit(&conn, &caller.sub, "app_transfer_ownership", json!({
                    "slug": app.slug, "actor_iss": caller.iss,
                    "from": {"iss": app.owner_iss, "sub": app.owner_sub},
                    "to": {"iss": iss, "sub": sub}
                })).await.map_err(internal)?;
                Ok(Json(OkResult { ok: true }))
            }).await
        }).await
    }

    #[tool(
        description = "Delete an app and its bundle/grant mappings. Members can delete their own private drafts; admins can delete any app."
    )]
    async fn app_delete(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<SlugParams>,
    ) -> Result<Json<OkResult>, ErrorData> {
        let access = self
            .access(&parts, "app_delete", AccessKind::Write)
            .await?
            .with_target(&params.slug);
        access.require(Role::Editor, "delete apps")?;
        let (caller, is_admin) = (access.caller, access.is_admin());
        access
            .run(async {
                let conn = self.db.connect().map_err(internal)?;
                db::transaction(&conn, internal, || async {
                    let Some(existing) = load_app(&conn, &params.slug).await.map_err(internal)? else {
                        return Err(refused(format!("App '{}' not found.", params.slug)));
                    };
                    if !is_admin
                        && !existing.private_owner(caller)
                    {
                        return Err(refused("Only hub admins can delete public apps."));
                    }

                    conn.execute(
                        "DELETE FROM bundle_apps WHERE app_slug = ?1",
                        [params.slug.as_str()],
                    )
                    .await
                    .map_err(internal)?;
                    conn.execute(
                        "DELETE FROM grants WHERE app_slug = ?1",
                        [params.slug.as_str()],
                    )
                    .await
                    .map_err(internal)?;
                    conn.execute(
                        "UPDATE access_requests SET status = 'denied', resolved_by = ?2, resolved_at = ?3, resolution_note = 'App deleted' WHERE app_slug = ?1 AND status = 'pending'",
                        (params.slug.as_str(), caller.sub.as_str(), Utc::now().to_rfc3339()),
                    ).await.map_err(internal)?;
                    conn.execute("DELETE FROM apps WHERE slug = ?1", [params.slug.as_str()])
                        .await
                        .map_err(internal)?;
                    members::audit(
                        &conn,
                        &caller.sub,
                        "app_delete",
                        json!({ "slug": params.slug }),
                    )
                    .await
                    .map_err(internal)?;
                    Ok(())
                })
                .await?;

                Ok(Json(OkResult { ok: true }))
            })
            .await
    }

    #[tool(
        description = "Return your personalized setup: your bundles, every app you have access to with ready-to-copy MCP setup commands for Claude Code, Codex, OpenCode, and Claude Desktop, plus public apps you can request access to.",
        annotations(read_only_hint = true)
    )]
    async fn my_setup(
        &self,
        Extension(parts): Extension<Parts>,
    ) -> Result<Json<MySetupResult>, ErrorData> {
        let access = self.access(&parts, "my_setup", AccessKind::Read).await?;
        access.require(Role::Editor, "view your setup")?;
        let (caller, hub_role) = (access.caller, access.role);
        access
            .run(async {
                let conn = self.db.connect().map_err(internal)?;

                let bundles = list_user_bundles(&conn, &caller.iss, &caller.sub)
                    .await
                    .map_err(internal)?;
                let apps = load_all_apps(&conn).await.map_err(internal)?;
                let role_map = effective_roles_for_user(&conn, &apps, &caller.iss, &caller.sub)
                    .await
                    .map_err(internal)?;

                let mut accessible_apps = Vec::new();
                let mut requestable_apps = Vec::new();

                for app in apps {
                    if app.status == "deprecated" {
                        continue;
                    }
                    if !app.visible_to(caller, false) {
                        continue;
                    }
                    let my_role = role_map.get(&app.slug).cloned();
                    let has_access = my_role.is_some();
                    if has_access {
                        let install_commands = build_install_commands(&app);
                        accessible_apps.push(SetupEntry {
                            slug: app.slug,
                            name: app.name,
                            kind: app.kind,
                            role: my_role,
                            url: app.url,
                            install_commands,
                        });
                    } else if app.visibility == "public" {
                        requestable_apps.push(app.slug);
                    }
                }

                Ok(Json(MySetupResult {
                    iss: caller.iss.clone(),
                    sub: caller.sub.clone(),
                    hub_role: hub_role.map(|r| r.as_str().into()),
                    bundles,
                    accessible_apps,
                    requestable_apps,
                }))
            })
            .await
    }

    #[tool(
        description = "Generate a guided starter prompt to build a new MCP Service (Rust, Turso), Internal App (Vite, shadcn/ui), and/or Website / E-Commerce (Next.js, SEO). Optionally pre-registers a private draft in the catalog."
    )]
    async fn create_app_prompt(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<CreateAppPromptParams>,
    ) -> Result<Json<CreateAppPromptResult>, ErrorData> {
        let access = self
            .access(&parts, "create_app_prompt", AccessKind::Write)
            .await?;
        access.require(Role::Editor, "generate app starter prompts")?;
        let (caller, is_admin) = (access.caller, access.is_admin());
        access
            .run(async {
                let mut raw_components: Vec<String> = normalize_list(params.components);
                if raw_components.is_empty() {
                    if let Some(k) = params
                        .kind
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        raw_components.push(k.to_string());
                    } else {
                        raw_components.push("mcp".into());
                    }
                }
                let mut normalized = Vec::new();
                for c in &raw_components {
                    let mapped = match c.as_str() {
                        "mcp" => "mcp",
                        "internal-app" | "claude-app" => "internal-app",
                        "website" | "webapp" => "website",
                        _ => {
                            return Err(refused(format!(
                                "Invalid component '{c}'. Use any combination of 'mcp', 'internal-app', and 'website'."
                            )));
                        }
                    };
                    normalized.push(mapped);
                }
                // Keep canonical display order: mcp -> internal-app -> website.
                let mut ordered = Vec::new();
                for c in ["mcp", "internal-app", "website"] {
                    if normalized.contains(&c) {
                        ordered.push(c.to_string());
                    }
                }
                // Map to the catalog `apps.kind` CHECK constraint without requiring a DB migration.
                let primary_kind = if ordered.iter().any(|c| c == "mcp") {
                    "mcp".to_string()
                } else {
                    "webapp".to_string()
                };

                let name = params.name.trim();
                if name.is_empty() {
                    return Err(refused("name cannot be empty."));
                }
                let slug = slugify(name);
                if slug.is_empty() {
                    return Err(refused("name must contain at least one letter or digit."));
                }

                let conn = self.db.connect().map_err(internal)?;
                let mut connected_details = Vec::new();
                for dep_slug in normalize_list(params.connected_mcps) {
                    let dep = load_app(&conn, &dep_slug).await.map_err(internal)?
                        .filter(|a| a.status == "live" && matches!(a.kind.as_str(), "mcp" | "external-mcp")
                            && !a.mcp_resource.is_empty() && a.visible_to(caller, is_admin))
                        .ok_or_else(|| refused("Selected MCP is unavailable."))?;
                    connected_details.push((dep.name, dep.slug, dep.mcp_resource));
                }

                let mut registered_draft = false;
                if params.register_draft {
                    let exists = load_app(&conn, &slug).await.map_err(internal)?.is_some();
                    if !exists {
                        let now = Utc::now().to_rfc3339();
                        let default_roles = r#"["viewer","editor","admin"]"#;
                        let tags_json = serde_json::to_string(&ordered).map_err(internal)?;
                        db::transaction(&conn, internal, || async {
                            require_active_member(&conn, &caller.iss, &caller.sub).await?;
                            conn.execute(
                                "INSERT INTO apps (
                                    slug, name, tagline, kind, visibility, status, url, health_url,
                                    mcp_resource, repo_url, usage_md, roles_json, tags_json, owner_sub,
                                    created_at, updated_at, owner_iss
                                 ) VALUES (?1, ?2, ?3, ?4, 'private', 'draft', '', '', '', '', '', ?5, ?6, ?7, ?8, ?8, ?9)",
                                (
                                    slug.as_str(),
                                    name,
                                    params.description.trim(),
                                    primary_kind.as_str(),
                                    default_roles,
                                    tags_json.as_str(),
                                    caller.sub.as_str(),
                                    now.as_str(),
                                    caller.iss.as_str(),
                                ),
                            )
                            .await
                            .map_err(internal)?;
                            Ok(())
                        }).await?;
                        registered_draft = true;
                    }
                }

                let prompt = build_starter_prompt(
                    &ordered,
                    name,
                    &slug,
                    params.description.trim(),
                    &self.base_url,
                    &connected_details,
                );
                Ok(Json(CreateAppPromptResult {
                    kind: primary_kind,
                    components: ordered,
                    slug,
                    registered_draft,
                    prompt,
                }))
            })
            .await
    }

    #[tool(
        description = "Mark an inactive app as active by restarting its review period. Allowed for the app owner or Hub admins."
    )]
    async fn app_keep_active(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<SlugParams>,
    ) -> Result<Json<AppRecord>, ErrorData> {
        let access = self
            .access(&parts, "app_keep_active", AccessKind::Write)
            .await?
            .with_target(&params.slug);
        access.require(Role::Editor, "confirm active apps")?;
        let is_admin = access.is_admin();
        let caller = access.caller;
        access
            .run(async {
                let conn = self.db.connect().map_err(internal)?;
                let existing = load_app(&conn, &params.slug)
                    .await
                    .map_err(internal)?
                    .ok_or_else(|| refused(format!("App '{}' not found.", params.slug)))?;
                if !is_admin && !existing.owned_by(caller) {
                    return Err(refused(
                        "Only a Hub admin or the app owner can mark this app active.",
                    ));
                }
                let now = Utc::now().to_rfc3339();
                conn.execute(
                    "UPDATE apps SET review_since = ?1, updated_at = ?1 WHERE slug = ?2",
                    (now.as_str(), params.slug.as_str()),
                )
                .await
                .map_err(internal)?;
                let mut updated = load_app(&conn, &params.slug)
                    .await
                    .map_err(internal)?
                    .ok_or_else(|| internal(anyhow::anyhow!("app disappeared after update")))?;
                updated.my_role = effective_role(&conn, &caller.iss, &caller.sub, &updated.slug)
                    .await
                    .map_err(internal)?;
                updated.has_access = updated.my_role.is_some();
                Ok(Json(updated))
            })
            .await
    }

    #[tool(
        description = "Request access to a public app (or a higher role on it). Hub admins can review and approve/deny pending requests."
    )]
    async fn access_request_create(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<AccessRequestCreateParams>,
    ) -> Result<Json<AccessRequest>, ErrorData> {
        let access = self
            .access(&parts, "access_request_create", AccessKind::Write)
            .await?
            .with_target(&params.app_slug);
        access.require(Role::Editor, "request app access")?;
        let (caller, is_admin) = (access.caller, access.is_admin());
        access
            .run(async {
                let conn = self.db.connect().map_err(internal)?;
                let Some(app) = load_app(&conn, &params.app_slug).await.map_err(internal)? else {
                    return Err(refused(format!("App '{}' not found.", params.app_slug)));
                };
                if app.visibility != "public" && !is_admin {
                    return Err(refused(format!("App '{}' is not public.", params.app_slug)));
                }
                if app.owner_admin(&caller.iss, &caller.sub) {
                    return Err(refused("The app owner already has admin access."));
                }
                let requested_role = params.requested_role.trim().to_string();
                if requested_role.is_empty() {
                    return Err(refused("requested_role cannot be empty."));
                }
                if !app.roles.is_empty() && !app.roles.iter().any(|r| r == &requested_role) {
                    return Err(refused(format!(
                        "Role '{}' is not valid for '{}'. Allowed roles: {}.",
                        requested_role,
                        app.slug,
                        app.roles.join(", ")
                    )));
                }

                let id = Uuid::new_v4().to_string();
                let now = Utc::now().to_rfc3339();
                let label = params.requester_label.trim().to_string();
                let reason = params.reason.trim().to_string();

                db::transaction(&conn, internal, || async {
                    conn.execute(
                        "INSERT INTO access_requests (
                            id, iss, sub, requester_label, app_slug, requested_role, reason, status, created_at
                         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', ?8)",
                        (
                            id.as_str(),
                            caller.iss.as_str(),
                            caller.sub.as_str(),
                            label.as_str(),
                            app.slug.as_str(),
                            requested_role.as_str(),
                            reason.as_str(),
                            now.as_str(),
                        ),
                    )
                    .await
                    .map_err(internal)?;
                    events::emit(
                        &conn,
                        &self.base_url,
                        "hub.access_request.created",
                        Some(&caller.sub),
                        json!({
                            "request_id": id,
                            "app_slug": app.slug,
                            "requested_role": requested_role,
                            "requester_label": label,
                        }),
                    )
                    .await
                    .map_err(internal)?;
                    Ok(())
                })
                .await?;

                Ok(Json(AccessRequest {
                    id,
                    iss: caller.iss.clone(),
                    sub: caller.sub.clone(),
                    requester_label: label,
                    app_slug: app.slug,
                    requested_role,
                    reason,
                    status: "pending".into(),
                    resolved_by: None,
                    resolved_at: None,
                    resolution_note: String::new(),
                    created_at: now,
                }))
            })
            .await
    }

    #[tool(
        description = "List access requests. Hub admins see all requests (filterable by status); members see their own requests and requests for apps they own.",
        annotations(read_only_hint = true)
    )]
    async fn access_requests_list(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<AccessRequestsListParams>,
    ) -> Result<Json<AccessRequestsList>, ErrorData> {
        let access = self
            .access(&parts, "access_requests_list", AccessKind::Read)
            .await?;
        access.require(Role::Editor, "list access requests")?;
        let (caller, is_admin) = (access.caller, access.is_admin());
        access
            .run(async {
                let conn = self.db.connect().map_err(internal)?;
                let filter = params.status.as_deref().unwrap_or_default().trim();
                let mut rows = conn
                    .query(
                        "SELECT r.id, r.iss, r.sub, r.requester_label, r.app_slug, r.requested_role, r.reason, \
                         r.status, r.resolved_by, r.resolved_at, r.resolution_note, r.created_at \
                         FROM access_requests r LEFT JOIN apps a ON a.slug = r.app_slug \
                         WHERE (?1 OR (r.iss = ?2 AND r.sub = ?3) OR (a.owner_iss = ?2 AND a.owner_sub = ?3)) \
                           AND (?4 = '' OR r.status = ?4) \
                         ORDER BY (r.status = 'pending') DESC, r.created_at DESC LIMIT 200",
                        (i64::from(is_admin), caller.iss.as_str(), caller.sub.as_str(), filter),
                    )
                    .await
                    .map_err(internal)?;

                let mut requests = Vec::new();
                while let Some(row) = rows.next().await.map_err(internal)? {
                    requests.push(AccessRequest {
                        id: row.get(0).map_err(internal)?,
                        iss: row.get(1).map_err(internal)?,
                        sub: row.get(2).map_err(internal)?,
                        requester_label: row.get(3).map_err(internal)?,
                        app_slug: row.get(4).map_err(internal)?,
                        requested_role: row.get(5).map_err(internal)?,
                        reason: row.get(6).map_err(internal)?,
                        status: row.get(7).map_err(internal)?,
                        resolved_by: row.get(8).map_err(internal)?,
                        resolved_at: row.get(9).map_err(internal)?,
                        resolution_note: row.get(10).map_err(internal)?,
                        created_at: row.get(11).map_err(internal)?,
                    });
                }
                Ok(Json(AccessRequestsList { requests }))
            })
            .await
    }

    #[tool(
        description = "Approve or deny a pending access request. Allowed for Hub admins or the app's owner (non-admin owners cannot approve their own requests). Approving automatically creates the per-user allow grant (with optional expires_in_hours)."
    )]
    async fn access_request_resolve(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<AccessRequestResolveParams>,
    ) -> Result<Json<AccessRequest>, ErrorData> {
        let access = self
            .access(&parts, "access_request_resolve", AccessKind::Admin)
            .await?
            .with_target(&params.request_id)
            .with_approval(ApprovalMode::HubApproval);
        access.require(Role::Editor, "resolve access requests")?;
        let (caller, is_admin) = (access.caller, access.is_admin());
        access
            .run(async {
                let new_status = match params.decision.as_str() {
                    "approve" => "approved",
                    "deny" => "denied",
                    _ => return Err(refused("decision must be 'approve' or 'deny'.")),
                };

                let conn = self.db.connect().map_err(internal)?;
                let mut rows = conn
                    .query(
                        "SELECT r.id, r.iss, r.sub, r.requester_label, r.app_slug, r.requested_role, r.reason, \
                         r.status, r.created_at \
                         FROM access_requests r \
                         WHERE r.id = ?1",
                        [params.request_id.as_str()],
                    )
                    .await
                    .map_err(internal)?;
                let Some(row) = rows.next().await.map_err(internal)? else {
                    return Err(refused(format!(
                        "Access request '{}' not found.",
                        params.request_id
                    )));
                };
                let req_id: String = row.get(0).map_err(internal)?;
                let iss: String = row.get(1).map_err(internal)?;
                let sub: String = row.get(2).map_err(internal)?;
                let requester_label: String = row.get(3).map_err(internal)?;
                let app_slug: String = row.get(4).map_err(internal)?;
                let requested_role: String = row.get(5).map_err(internal)?;
                let reason: String = row.get(6).map_err(internal)?;
                let current_status: String = row.get(7).map_err(internal)?;
                let created_at: String = row.get(8).map_err(internal)?;
                drop(rows);

                if current_status != "pending" {
                    return Err(refused(format!(
                        "Access request '{}' is already '{}'.",
                        req_id, current_status
                    )));
                }

                let now = Utc::now();
                let now_str = now.to_rfc3339();
                let expires_at = params
                    .expires_in_hours
                    .map(|h| (now + Duration::hours(h.clamp(1, 24 * 365))).to_rfc3339());
                let note = params.note.trim().to_string();

                db::transaction(&conn, internal, || async {
                    let app = load_app(&conn, &app_slug).await.map_err(internal)?
                        .ok_or_else(|| refused("App not found."))?;
                    authorize_access_request_resolution(
                        is_admin, &app.owner_iss, &app.owner_sub, &caller.iss, &caller.sub, &iss, &sub,
                    )?;
                    if new_status == "approved" && app.owner_admin(&iss, &sub) {
                        return Err(refused("The app owner already has admin access."));
                    }
                    let changed = conn.execute(
                        "UPDATE access_requests SET status = ?1, resolved_by = ?2, resolved_at = ?3, resolution_note = ?4 \
                         WHERE id = ?5 AND status = 'pending'",
                        (
                            new_status,
                            caller.sub.as_str(),
                            now_str.as_str(),
                            note.as_str(),
                            req_id.as_str(),
                        ),
                    )
                    .await
                    .map_err(internal)?;

                    if changed != 1 {
                        return Err(refused("Access request is no longer pending."));
                    }

                    if new_status == "approved" {
                        conn.execute(
                            "INSERT INTO grants (iss, sub, app_slug, role, effect, label, expires_at, created_at, created_by) \
                             VALUES (?1, ?2, ?3, ?4, 'allow', ?5, ?6, ?7, ?8) \
                             ON CONFLICT (iss, sub, app_slug) DO UPDATE SET \
                               role = excluded.role, effect = 'allow', label = excluded.label, \
                               expires_at = excluded.expires_at, created_at = excluded.created_at, created_by = excluded.created_by",
                            (
                                iss.as_str(),
                                sub.as_str(),
                                app_slug.as_str(),
                                requested_role.as_str(),
                                requester_label.as_str(),
                                expires_at.as_deref(),
                                now_str.as_str(),
                                caller.sub.as_str(),
                            ),
                        )
                        .await
                        .map_err(internal)?;
                    }

                    members::audit(
                        &conn,
                        &caller.sub,
                        "access_request_resolve",
                        json!({
                            "request_id": req_id,
                            "decision": new_status,
                            "app_slug": app_slug,
                            "sub": sub,
                            "role": requested_role,
                            "expires_at": expires_at,
                        }),
                    )
                    .await
                    .map_err(internal)?;

                    events::emit(
                        &conn,
                        &self.base_url,
                        "hub.access_request.resolved",
                        Some(&caller.sub),
                        json!({
                            "request_id": req_id,
                            "decision": new_status,
                            "app_slug": app_slug,
                            "sub": sub,
                            "role": requested_role,
                        }),
                    )
                    .await
                    .map_err(internal)?;
                    Ok(())
                })
                .await?;

                Ok(Json(AccessRequest {
                    id: req_id,
                    iss,
                    sub,
                    requester_label,
                    app_slug,
                    requested_role,
                    reason,
                    status: new_status.into(),
                    resolved_by: Some(caller.sub.clone()),
                    resolved_at: Some(now_str),
                    resolution_note: note,
                    created_at,
                }))
            })
            .await
    }

    #[tool(
        description = "List all role bundles and the apps + roles each bundle grants.",
        annotations(read_only_hint = true)
    )]
    async fn bundles_list(
        &self,
        Extension(parts): Extension<Parts>,
    ) -> Result<Json<BundlesList>, ErrorData> {
        let access = self
            .access(&parts, "bundles_list", AccessKind::Read)
            .await?;
        access.require(Role::Editor, "list bundles")?;
        access
            .run(async {
                let conn = self.db.connect().map_err(internal)?;
                let bundles = load_all_bundles(&conn).await.map_err(internal)?;
                Ok(Json(BundlesList { bundles }))
            })
            .await
    }

    #[tool(
        description = "Create or replace a role bundle (e.g. `marketing` -> headcode-www:editor, shopify:external). Admin only."
    )]
    async fn bundle_upsert(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<BundleUpsertParams>,
    ) -> Result<Json<Bundle>, ErrorData> {
        let access = self
            .access(&parts, "bundle_upsert", AccessKind::Admin)
            .await?
            .with_target(&params.slug);
        access.require(Role::Admin, "manage bundles")?;
        let caller = access.caller;
        access
            .run(async {
                let slug = validate_slug(&params.slug)?;
                let name = params.name.trim().to_string();
                if name.is_empty() {
                    return Err(refused("Bundle name cannot be empty."));
                }
                let now = Utc::now().to_rfc3339();
                let conn = self.db.connect().map_err(internal)?;

                // Validate referenced apps exist.
                for mapping in &params.apps {
                    let Some(app) = load_app(&conn, &mapping.app_slug).await.map_err(internal)? else {
                        return Err(refused(format!(
                            "App '{}' in bundle does not exist.",
                            mapping.app_slug
                        )));
                    };
                    if mapping.role.trim().is_empty() {
                        return Err(refused(format!(
                            "Role for app '{}' cannot be empty.",
                            mapping.app_slug
                        )));
                    }
                    if !app.roles.is_empty() && !app.roles.iter().any(|r| r == mapping.role.trim()) {
                        return Err(refused(format!(
                            "Role '{}' is not valid for '{}'. Allowed roles: {}.",
                            mapping.role,
                            app.slug,
                            app.roles.join(", ")
                        )));
                    }
                }

                db::transaction(&conn, internal, || async {
                    conn.execute(
                        "INSERT INTO bundles (slug, name, description, updated_at) VALUES (?1, ?2, ?3, ?4) \
                         ON CONFLICT (slug) DO UPDATE SET name = excluded.name, description = excluded.description, updated_at = excluded.updated_at",
                        (
                            slug.as_str(),
                            name.as_str(),
                            params.description.trim(),
                            now.as_str(),
                        ),
                    )
                    .await
                    .map_err(internal)?;

                    conn.execute("DELETE FROM bundle_apps WHERE bundle_slug = ?1", [slug.as_str()])
                        .await
                        .map_err(internal)?;

                    for mapping in &params.apps {
                        conn.execute(
                            "INSERT INTO bundle_apps (bundle_slug, app_slug, role) VALUES (?1, ?2, ?3)",
                            (slug.as_str(), mapping.app_slug.as_str(), mapping.role.trim()),
                        )
                        .await
                        .map_err(internal)?;
                    }

                    members::audit(
                        &conn,
                        &caller.sub,
                        "bundle_upsert",
                        json!({ "slug": slug, "app_count": params.apps.len() }),
                    )
                    .await
                    .map_err(internal)?;
                    Ok(())
                })
                .await?;

                Ok(Json(Bundle {
                    slug,
                    name,
                    description: params.description.trim().to_string(),
                    apps: params.apps,
                    updated_at: now,
                }))
            })
            .await
    }

    #[tool(description = "Delete a role bundle and remove its assignments. Admin only.")]
    async fn bundle_delete(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<SlugParams>,
    ) -> Result<Json<OkResult>, ErrorData> {
        let access = self
            .access(&parts, "bundle_delete", AccessKind::Admin)
            .await?
            .with_target(&params.slug);
        access.require(Role::Admin, "delete bundles")?;
        let caller = access.caller;
        access
            .run(async {
                let conn = self.db.connect().map_err(internal)?;
                db::transaction(&conn, internal, || async {
                    conn.execute(
                        "DELETE FROM bundle_apps WHERE bundle_slug = ?1",
                        [params.slug.as_str()],
                    )
                    .await
                    .map_err(internal)?;
                    conn.execute(
                        "DELETE FROM user_bundles WHERE bundle_slug = ?1",
                        [params.slug.as_str()],
                    )
                    .await
                    .map_err(internal)?;
                    conn.execute(
                        "DELETE FROM invite_bundles WHERE bundle_slug = ?1",
                        [params.slug.as_str()],
                    )
                    .await
                    .map_err(internal)?;
                    conn.execute(
                        "DELETE FROM bundles WHERE slug = ?1",
                        [params.slug.as_str()],
                    )
                    .await
                    .map_err(internal)?;
                    members::audit(
                        &conn,
                        &caller.sub,
                        "bundle_delete",
                        json!({ "slug": params.slug }),
                    )
                    .await
                    .map_err(internal)?;
                    Ok(())
                })
                .await?;
                Ok(Json(OkResult { ok: true }))
            })
            .await
    }

    #[tool(
        description = "Set the complete list of role bundles assigned to a user (by iss + sub). Admin only."
    )]
    async fn user_bundles_set(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<UserBundlesSetParams>,
    ) -> Result<Json<UserBundlesResult>, ErrorData> {
        let access = self
            .access(&parts, "user_bundles_set", AccessKind::Admin)
            .await?
            .with_target(params.sub.trim());
        access.require(Role::Admin, "assign user bundles")?;
        let caller = access.caller;
        access
            .run(async {
                let iss = params
                    .iss
                    .as_deref()
                    .unwrap_or(&caller.iss)
                    .trim_end_matches('/')
                    .to_string();
                let sub = params.sub.trim().to_string();
                if sub.is_empty() {
                    return Err(refused("sub cannot be empty."));
                }
                let bundles = normalize_list(params.bundles);
                let conn = self.db.connect().map_err(internal)?;

                for b in &bundles {
                    if !bundle_exists(&conn, b).await.map_err(internal)? {
                        return Err(refused(format!("Bundle '{b}' does not exist.")));
                    }
                }

                let now = Utc::now().to_rfc3339();
                let label = params.label.trim().to_string();

                db::transaction(&conn, internal, || async {
                    conn.execute(
                        "DELETE FROM user_bundles WHERE iss = ?1 AND sub = ?2",
                        (iss.as_str(), sub.as_str()),
                    )
                    .await
                    .map_err(internal)?;

                    for b in &bundles {
                        conn.execute(
                            "INSERT INTO user_bundles (iss, sub, bundle_slug, label, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                            (iss.as_str(), sub.as_str(), b.as_str(), label.as_str(), now.as_str()),
                        )
                        .await
                        .map_err(internal)?;
                    }

                    members::audit(
                        &conn,
                        &caller.sub,
                        "user_bundles_set",
                        json!({ "iss": iss, "sub": sub, "bundles": bundles }),
                    )
                    .await
                    .map_err(internal)?;
                    Ok(())
                })
                .await?;

                Ok(Json(UserBundlesResult { iss, sub, bundles }))
            })
            .await
    }

    #[tool(
        description = "Set an explicit per-user allow or deny override for one app, with optional expires_in_hours (just-in-time access). Overrides bundles. Admin only."
    )]
    async fn grant_set(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<GrantSetParams>,
    ) -> Result<Json<GrantResult>, ErrorData> {
        let access = self
            .access(&parts, "grant_set", AccessKind::Admin)
            .await?
            .with_target(format!("{}:{}", params.app_slug, params.sub.trim()));
        access.require(Role::Admin, "manage explicit grants")?;
        let caller = access.caller;
        access
            .run(async {
                let iss = params
                    .iss
                    .as_deref()
                    .unwrap_or(&caller.iss)
                    .trim_end_matches('/')
                    .to_string();
                let sub = params.sub.trim().to_string();
                if sub.is_empty() {
                    return Err(refused("sub cannot be empty."));
                }
                let effect = params.effect.unwrap_or_else(|| "allow".into());
                if !matches!(effect.as_str(), "allow" | "deny") {
                    return Err(refused("effect must be 'allow' or 'deny'."));
                }

                let conn = self.db.connect().map_err(internal)?;
                let Some(app) = load_app(&conn, &params.app_slug).await.map_err(internal)? else {
                    return Err(refused(format!("App '{}' not found.", params.app_slug)));
                };

                let role = if effect == "deny" {
                    String::new()
                } else {
                    let r = params.role.trim().to_string();
                    if r.is_empty() {
                        return Err(refused("role is required when effect is 'allow'."));
                    }
                    if !app.roles.is_empty() && !app.roles.iter().any(|allowed| allowed == &r) {
                        return Err(refused(format!(
                            "Role '{}' is not valid for '{}'. Allowed roles: {}.",
                            r,
                            app.slug,
                            app.roles.join(", ")
                        )));
                    }
                    r
                };

                let now = Utc::now();
                let now_str = now.to_rfc3339();
                let expires_at = params
                    .expires_in_hours
                    .map(|h| (now + Duration::hours(h.clamp(1, 24 * 365))).to_rfc3339());
                let label = params.label.trim().to_string();

                db::transaction(&conn, internal, || async {
                    reject_owner_grant(&conn, &app.slug, &iss, &sub).await?;
                    conn.execute(
                        "INSERT INTO grants (iss, sub, app_slug, role, effect, label, expires_at, created_at, created_by) \
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
                         ON CONFLICT (iss, sub, app_slug) DO UPDATE SET \
                           role = excluded.role, effect = excluded.effect, label = excluded.label, \
                           expires_at = excluded.expires_at, created_at = excluded.created_at, created_by = excluded.created_by",
                        (
                            iss.as_str(),
                            sub.as_str(),
                            app.slug.as_str(),
                            role.as_str(),
                            effect.as_str(),
                            label.as_str(),
                            expires_at.as_deref(),
                            now_str.as_str(),
                            caller.sub.as_str(),
                        ),
                    )
                    .await
                    .map_err(internal)?;
                    members::audit(
                        &conn,
                        &caller.sub,
                        "grant_set",
                        json!({
                            "iss": iss,
                            "sub": sub,
                            "app_slug": app.slug,
                            "role": role,
                            "effect": effect,
                            "expires_at": expires_at,
                        }),
                    )
                    .await
                    .map_err(internal)?;
                    Ok(())
                })
                .await?;

                Ok(Json(GrantResult {
                    iss,
                    sub,
                    app_slug: app.slug,
                    role,
                    effect,
                    expires_at,
                }))
            })
            .await
    }

    #[tool(
        description = "Remove a per-user allow/deny grant override (falling back to bundles). Admin only."
    )]
    async fn grant_revoke(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<GrantRevokeParams>,
    ) -> Result<Json<OkResult>, ErrorData> {
        let access = self
            .access(&parts, "grant_revoke", AccessKind::Admin)
            .await?
            .with_target(format!("{}:{}", params.app_slug, params.sub));
        access.require(Role::Admin, "revoke grants")?;
        let caller = access.caller;
        access
            .run(async {
                let iss = params
                    .iss
                    .as_deref()
                    .unwrap_or(&caller.iss)
                    .trim_end_matches('/')
                    .to_string();
                let conn = self.db.connect().map_err(internal)?;
                db::transaction(&conn, internal, || async {
                    conn.execute(
                        "DELETE FROM grants WHERE iss = ?1 AND sub = ?2 AND app_slug = ?3",
                        (iss.as_str(), params.sub.as_str(), params.app_slug.as_str()),
                    )
                    .await
                    .map_err(internal)?;
                    members::audit(
                        &conn,
                        &caller.sub,
                        "grant_revoke",
                        json!({ "iss": iss, "sub": params.sub, "app_slug": params.app_slug }),
                    )
                    .await
                    .map_err(internal)?;
                    Ok(())
                })
                .await?;
                Ok(Json(OkResult { ok: true }))
            })
            .await
    }

    #[tool(
        description = "List Hub members and open one-time invites. Admin only.",
        annotations(read_only_hint = true)
    )]
    async fn members_list(
        &self,
        Extension(parts): Extension<Parts>,
    ) -> Result<Json<MembersResult>, ErrorData> {
        let access = self
            .access(&parts, "members_list", AccessKind::Admin)
            .await?;
        access.require(Role::Admin, "list members")?;
        access
            .run(async {
                let conn = self.db.connect().map_err(internal)?;
                let mut suspended = BTreeSet::new();
                let mut rows = conn
                    .query("SELECT iss, sub FROM members WHERE suspended = 1", ())
                    .await
                    .map_err(internal)?;
                while let Some(row) = rows.next().await.map_err(internal)? {
                    suspended.insert((
                        row.get::<String>(0).map_err(internal)?,
                        row.get::<String>(1).map_err(internal)?,
                    ));
                }
                drop(rows);
                let members = members::list_members(&conn)
                    .await
                    .map_err(internal)?
                    .into_iter()
                    .map(|member| HubMember {
                        suspended: suspended.contains(&(member.iss.clone(), member.sub.clone())),
                        member,
                    })
                    .collect();
                let invites = members::list_open_invites(&conn).await.map_err(internal)?;
                Ok(Json(MembersResult { members, invites }))
            })
            .await
    }

    #[tool(
        description = "Create a hashed one-time invite token for onboarding a new company member (with optional starter bundles). The raw token is returned once. Admin only."
    )]
    async fn invite_create(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<InviteCreateParams>,
    ) -> Result<Json<InviteCreated>, ErrorData> {
        let access = self
            .access(&parts, "invite_create", AccessKind::Admin)
            .await?;
        access.require(Role::Admin, "create invites")?;
        let caller = access.caller;
        access
            .run(async {
                let Some(role) = Role::parse(&params.role) else {
                    return Err(refused("role must be 'editor' or 'admin'."));
                };
                let bundles = normalize_list(params.bundles);
                let conn = self.db.connect().map_err(internal)?;
                for b in &bundles {
                    if !bundle_exists(&conn, b).await.map_err(internal)? {
                        return Err(refused(format!("Bundle '{b}' does not exist.")));
                    }
                }
                let ttl = params.ttl_hours.unwrap_or(24);
                let (invite, token) = db::transaction(&conn, internal, || async {
                    let (info, raw_token) =
                        members::create_invite(&conn, role, &params.label, ttl, &caller.sub)
                            .await
                            .map_err(internal)?;
                    for b in &bundles {
                        conn.execute(
                            "INSERT INTO invite_bundles (invite_id, bundle_slug) VALUES (?1, ?2)",
                            (info.id.as_str(), b.as_str()),
                        )
                        .await
                        .map_err(internal)?;
                    }
                    Ok((info, raw_token))
                })
                .await?;

                Ok(Json(InviteCreated {
                    invite,
                    bundles,
                    token,
                }))
            })
            .await
    }

    #[tool(
        description = "Redeem a one-time invite token to join mstack Hub and automatically receive any starter role bundles attached to the invite."
    )]
    async fn invite_redeem(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<InviteRedeemParams>,
    ) -> Result<Json<InviteRedeemed>, ErrorData> {
        let caller = auth::caller(&parts)?;
        let call = ToolCall::new(
            SERVICE_NAME,
            "invite_redeem",
            AccessKind::Admin,
            caller,
            &parts,
        );
        call.run(async {
            let conn = self.db.connect().map_err(internal)?;
            let token_hash = members::hash_token(params.token.trim());

            let result = db::transaction(&conn, internal, || async {
                // Find the invite id before redeeming so we can attach starter bundles.
                let mut id_rows = conn
                    .query(
                        "SELECT id FROM invites WHERE token_hash = ?1 AND redeemed_at IS NULL",
                        [token_hash.as_str()],
                    )
                    .await
                    .map_err(internal)?;
                let invite_id: Option<String> = match id_rows.next().await.map_err(internal)? {
                    Some(row) => Some(row.get(0).map_err(internal)?),
                    None => None,
                };
                drop(id_rows);

                let Some(member) = members::redeem_invite(&conn, caller, &params.token)
                    .await
                    .map_err(internal)?
                else {
                    return Ok(None);
                };

                let mut attached = Vec::new();
                if let Some(id) = invite_id {
                    let mut b_rows = conn
                        .query(
                            "SELECT bundle_slug FROM invite_bundles WHERE invite_id = ?1 ORDER BY bundle_slug",
                            [id.as_str()],
                        )
                        .await
                        .map_err(internal)?;
                    while let Some(row) = b_rows.next().await.map_err(internal)? {
                        attached.push(row.get::<String>(0).map_err(internal)?);
                    }
                    drop(b_rows);

                    let now = Utc::now().to_rfc3339();
                    for b in &attached {
                        conn.execute(
                            "INSERT OR IGNORE INTO user_bundles (iss, sub, bundle_slug, label, created_at) \
                             VALUES (?1, ?2, ?3, ?4, ?5)",
                            (
                                caller.iss.as_str(),
                                caller.sub.as_str(),
                                b.as_str(),
                                member.label.as_str(),
                                now.as_str(),
                            ),
                        )
                        .await
                        .map_err(internal)?;
                    }
                }

                Ok(Some((member, attached)))
            })
            .await?;

            let Some((member, bundles)) = result else {
                return Err(refused(
                    "Invite token is invalid, expired, or already used.",
                ));
            };

            Ok(Json(InviteRedeemed {
                role: member.role.as_str().into(),
                bundles,
            }))
        })
        .await
    }

    #[tool(description = "Revoke an open (unredeemed) one-time invite by id. Admin only.")]
    async fn invite_revoke(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<InviteRevokeParams>,
    ) -> Result<Json<OkResult>, ErrorData> {
        let access = self
            .access(&parts, "invite_revoke", AccessKind::Admin)
            .await?
            .with_target(&params.id);
        access.require(Role::Admin, "revoke invites")?;
        let caller = access.caller;
        access
            .run(async {
                let conn = self.db.connect().map_err(internal)?;
                let revoked = db::transaction(&conn, internal, || async {
                    conn.execute(
                        "DELETE FROM invite_bundles WHERE invite_id = ?1",
                        [params.id.as_str()],
                    )
                    .await
                    .map_err(internal)?;
                    members::revoke_invite(&conn, &params.id, &caller.sub)
                        .await
                        .map_err(internal)
                })
                .await?;
                if !revoked {
                    return Err(refused("Open invite not found."));
                }
                Ok(Json(OkResult { ok: true }))
            })
            .await
    }

    #[tool(
        description = "Suspend or restore a member's Hub access and new app role claims. Keeps their apps and grants intact. Hub admins only."
    )]
    async fn member_suspend(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<MemberSuspensionParams>,
    ) -> Result<Json<OkResult>, ErrorData> {
        let access = self
            .access(&parts, "member_suspend", AccessKind::Admin)
            .await?
            .with_target(&params.sub);
        access.require(Role::Admin, "suspend or restore members")?;
        let caller = access.caller;
        access
            .run(async {
                let iss = params
                    .iss
                    .as_deref()
                    .unwrap_or(&caller.iss)
                    .trim_end_matches('/');
                let sub = params.sub.trim();
                if iss == caller.iss && sub == caller.sub {
                    return Err(refused("You cannot suspend your own account."));
                }
                let conn = self.db.connect().map_err(internal)?;
                db::transaction(&conn, internal, || async {
                    require_active_member(&conn, &caller.iss, &caller.sub).await?;
                    let changed = conn
                        .execute(
                            "UPDATE members SET suspended=?1 WHERE iss=?2 AND sub=?3",
                            (i64::from(params.suspended), iss, sub),
                        )
                        .await
                        .map_err(internal)?;
                    if changed != 1 {
                        return Err(refused("Member not found."));
                    }
                    members::audit(&conn, &caller.sub, "member_suspend", json!({
                    "actor_iss": caller.iss, "iss": iss, "sub": sub, "suspended": params.suspended
                })).await.map_err(internal)?;
                    Ok(Json(OkResult { ok: true }))
                })
                .await
            })
            .await
    }

    #[tool(
        description = "Revoke a Hub member and clear their bundles and grants. Transfer their apps first. The last active admin is protected. Admin only."
    )]
    async fn member_revoke(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<MemberRevokeParams>,
    ) -> Result<Json<OkResult>, ErrorData> {
        let access = self
            .access(&parts, "member_revoke", AccessKind::Admin)
            .await?
            .with_target(&params.sub);
        access.require(Role::Admin, "revoke members")?;
        let caller = access.caller;
        access
            .run(async {
                let iss = params
                    .iss
                    .as_deref()
                    .unwrap_or(&caller.iss)
                    .trim_end_matches('/')
                    .to_string();
                let conn = self.db.connect().map_err(internal)?;
                let update = db::transaction(&conn, internal, || async {
                    require_active_member(&conn, &caller.iss, &caller.sub).await?;
                    let mut owners = conn.query(
                        "SELECT slug FROM apps WHERE owner_iss = ?1 AND owner_sub = ?2 ORDER BY slug",
                        (iss.as_str(), params.sub.as_str()),
                    ).await.map_err(internal)?;
                    let mut slugs = Vec::new();
                    while let Some(row) = owners.next().await.map_err(internal)? {
                        slugs.push(row.get::<String>(0).map_err(internal)?);
                    }
                    drop(owners);
                    if !slugs.is_empty() {
                        return Err(refused(format!("Transfer ownership first: {}. For immediate suspension use member_suspend.", slugs.join(", "))));
                    }
                    if caller.iss == iss && caller.sub == params.sub {
                        let mut others = conn.query(
                            "SELECT sub,iss FROM members WHERE role='admin' AND suspended=0 AND NOT (iss=?1 AND sub=?2) LIMIT 1",
                            (iss.as_str(), params.sub.as_str()),
                        ).await.map_err(internal)?;
                        let Some(other) = others.next().await.map_err(internal)? else {
                            return Ok(MemberUpdate::LastAdmin);
                        };
                        drop(others);
                        require_active_member(&conn, &other.get::<String>(1).map_err(internal)?, &other.get::<String>(0).map_err(internal)?).await?;
                    }
                    let res = members::revoke_member(&conn, &iss, &params.sub, &caller.sub)
                        .await
                        .map_err(internal)?;
                    if res == MemberUpdate::Updated {
                        conn.execute(
                            "UPDATE access_requests SET status = 'denied', resolved_by = ?3, resolved_at = ?4, resolution_note = 'Membership revoked' WHERE iss = ?1 AND sub = ?2 AND status = 'pending'",
                            (iss.as_str(), params.sub.as_str(), caller.sub.as_str(), Utc::now().to_rfc3339()),
                        ).await.map_err(internal)?;
                        conn.execute(
                            "DELETE FROM user_bundles WHERE iss = ?1 AND sub = ?2",
                            (iss.as_str(), params.sub.as_str()),
                        )
                        .await
                        .map_err(internal)?;
                        conn.execute(
                            "DELETE FROM grants WHERE iss = ?1 AND sub = ?2",
                            (iss.as_str(), params.sub.as_str()),
                        )
                        .await
                        .map_err(internal)?;
                    }
                    Ok(res)
                })
                .await?;

                match update {
                    MemberUpdate::Updated => Ok(Json(OkResult { ok: true })),
                    MemberUpdate::NotFound => Err(refused("Member not found.")),
                    MemberUpdate::LastAdmin => Err(refused("Cannot revoke the last Hub admin.")),
                }
            })
            .await
    }

    #[tool(
        description = "Create a point-in-time Turso snapshot backup via VACUUM INTO. Admin only."
    )]
    async fn backup_snapshot(
        &self,
        Extension(parts): Extension<Parts>,
    ) -> Result<Json<BackupResult>, ErrorData> {
        let access = self
            .access(&parts, "backup_snapshot", AccessKind::Admin)
            .await?;
        access.require(Role::Admin, "create backups")?;
        access
            .run(async {
                let name = format!("hub-{}.db", Utc::now().format("%Y%m%d-%H%M%S"));
                let dest = self.data_dir.join("backups").join(name);
                let size_bytes = self.db.backup_to(&dest).await.map_err(internal)?;
                Ok(Json(BackupResult {
                    path: dest.to_string_lossy().into_owned(),
                    size_bytes,
                }))
            })
            .await
    }
}

impl Hub {
    async fn access<'a>(
        &self,
        parts: &'a Parts,
        tool_name: &'static str,
        access_kind: AccessKind,
    ) -> Result<Access<'a>, ErrorData> {
        let caller = auth::caller(parts)?;
        let conn = self.db.connect().map_err(internal)?;
        let mut call = ToolCall::new(SERVICE_NAME, tool_name, access_kind, caller, parts);
        let role = match membership(&conn, &caller.iss, &caller.sub)
            .await
            .map_err(internal)?
        {
            Some((_, true)) => return Err(call.deny("Hub membership suspended.")),
            Some((role, false)) => Some(role),
            None => None,
        };
        if let Some(r) = role {
            call = call.with_actor_role(r.as_str());
        }
        Ok(Access { caller, role, call })
    }
}

async fn membership(conn: &Connection, iss: &str, sub: &str) -> Result<Option<(Role, bool)>> {
    let mut rows = conn
        .query(
            "SELECT role, suspended FROM members WHERE iss=?1 AND sub=?2",
            (iss, sub),
        )
        .await?;
    let Some(row) = rows.next().await? else {
        return Ok(None);
    };
    let suspended = row.get::<i64>(1)? != 0;
    Ok(Role::parse(&row.get::<String>(0)?).map(|role| (role, suspended)))
}

async fn reject_owner_grant(
    conn: &Connection,
    slug: &str,
    iss: &str,
    sub: &str,
) -> Result<(), ErrorData> {
    if load_app(conn, slug)
        .await
        .map_err(internal)?
        .is_some_and(|app| app.owner_admin(iss, sub))
    {
        return Err(refused(
            "Owners have admin access. Transfer ownership first or suspend the member.",
        ));
    }
    Ok(())
}

async fn check_resource(conn: &Connection, slug: &str, resource: &str) -> Result<(), ErrorData> {
    if !resource.is_empty() && conn.query(
        "SELECT 1 FROM apps WHERE kind='mcp' AND status='live' AND mcp_resource=?1 AND slug<>?2 LIMIT 1",
        (resource, slug),
    ).await.map_err(internal)?.next().await.map_err(internal)?.is_some() {
        return Err(refused("Another live app already uses this MCP resource."));
    }
    Ok(())
}

// Touch the target row inside the ownership transaction to conflict with concurrent removal.
async fn require_active_member(conn: &Connection, iss: &str, sub: &str) -> Result<(), ErrorData> {
    let changed = conn
        .execute(
            "UPDATE members SET suspended = 0 WHERE iss=?1 AND sub=?2 AND suspended=0",
            (iss, sub),
        )
        .await
        .map_err(internal)?;
    if changed != 1 || iss.is_empty() || sub.is_empty() {
        return Err(refused("Choose an active Hub member as owner."));
    }
    Ok(())
}

/// Resolves effective role for `(iss, sub)` on a target MCP resource URL (called by `mstack-auth`).
pub async fn effective_role_for_resource(
    conn: &Connection,
    iss: &str,
    sub: &str,
    resource: &str,
) -> Result<(Option<String>, Option<String>)> {
    let trimmed = resource.trim().trim_end_matches('/');
    let mut rows = conn
        .query(
            "SELECT slug FROM apps WHERE mcp_resource = ?1 AND mcp_resource != '' AND kind = 'mcp' AND status = 'live' LIMIT 2",
            [trimmed],
        )
        .await?;
    let Some(row) = rows.next().await? else {
        return Ok((None, None));
    };
    let app_slug: String = row.get(0)?;
    if rows.next().await?.is_some() {
        anyhow::bail!("Ambiguous MCP resource");
    }
    drop(rows);
    let role = effective_role(conn, iss, sub, &app_slug).await?;
    Ok((Some(app_slug), role))
}

/// Increments the aggregate, zero-PII usage counter and `last_used_at` timestamp for an app.
/// Called when `mstack-auth` successfully resolves an authorized role for the app's MCP resource.
pub async fn record_app_usage(conn: &Connection, app_slug: &str) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    conn.execute(
        "UPDATE apps SET usage_count = usage_count + 1, last_used_at = ?1 WHERE slug = ?2",
        (now.as_str(), app_slug),
    )
    .await?;
    Ok(())
}

/// Lists all active internal MCP resource URLs so `mstack-auth` can auto-register them.
pub async fn list_live_mcp_resources(conn: &Connection) -> Result<Vec<String>> {
    let mut rows = conn
        .query(
            "SELECT DISTINCT mcp_resource FROM apps \
             WHERE kind = 'mcp' AND mcp_resource != '' AND status = 'live' \
             ORDER BY mcp_resource",
            (),
        )
        .await?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        let url: String = row.get(0)?;
        if !url.is_empty() {
            out.push(url);
        }
    }
    Ok(out)
}

/// Keep the catalog, individual app details and OAuth role lookup on the same rules.
pub async fn effective_role(
    conn: &Connection,
    iss: &str,
    sub: &str,
    app_slug: &str,
) -> Result<Option<String>> {
    let Some(app) = load_app(conn, app_slug).await? else {
        return Ok(None);
    };
    Ok(effective_roles_for_user(conn, &[app], iss, sub)
        .await?
        .remove(app_slug))
}

async fn effective_roles_for_user(
    conn: &Connection,
    apps: &[AppRecord],
    iss: &str,
    sub: &str,
) -> Result<HashMap<String, String>> {
    let iss = iss.trim_end_matches('/');
    let now = Utc::now().to_rfc3339();
    let membership = membership(conn, iss, sub).await?;
    if matches!(membership, Some((_, true))) {
        return Ok(HashMap::new());
    }
    let filter = if let [app] = apps {
        app.slug.as_str()
    } else {
        ""
    };
    let roles_by_app: HashMap<_, _> = apps
        .iter()
        .map(|a| (a.slug.as_str(), a.roles.as_slice()))
        .collect();

    // Start from bundle grants.
    let mut bundle_candidates: HashMap<String, Vec<String>> = HashMap::new();
    let mut b_rows = conn
        .query(
            "SELECT ba.app_slug, ba.role FROM user_bundles ub \
             JOIN bundle_apps ba ON ba.bundle_slug = ub.bundle_slug \
             WHERE ub.iss = ?1 AND ub.sub = ?2 AND (?3='' OR ba.app_slug=?3)",
            (iss, sub, filter),
        )
        .await?;
    while let Some(row) = b_rows.next().await? {
        let slug: String = row.get(0)?;
        let role: String = row.get(1)?;
        bundle_candidates.entry(slug).or_default().push(role);
    }
    drop(b_rows);

    let mut resolved = HashMap::new();
    for (slug, candidates) in bundle_candidates {
        let order = roles_by_app.get(slug.as_str()).copied().unwrap_or(&[]);
        if let Some(best) = pick_highest_role(&candidates, order) {
            resolved.insert(slug, best);
        }
    }

    // Existing security denials remain in force until reviewed. New owner overrides are refused.
    let mut denied = BTreeSet::new();
    let mut g_rows = conn
        .query(
            "SELECT app_slug, role, effect, expires_at FROM grants WHERE iss = ?1 AND sub = ?2 AND (?3='' OR app_slug=?3)",
            (iss, sub, filter),
        )
        .await?;
    while let Some(row) = g_rows.next().await? {
        let slug: String = row.get(0)?;
        let role: String = row.get(1)?;
        let effect: String = row.get(2)?;
        let expires_at: Option<String> = row.get(3)?;
        if expires_at.as_deref().is_some_and(|e| e <= now.as_str()) {
            continue;
        }
        if effect == "deny" {
            resolved.remove(&slug);
            denied.insert(slug);
        } else if !role.is_empty() {
            resolved.insert(slug, role);
        }
    }

    // Ownership is tied to an active member, never to an email, a seed or a loose subject.
    if membership.is_some() {
        for app in apps
            .iter()
            .filter(|app| app.owner_admin(iss, sub) && !denied.contains(&app.slug))
        {
            resolved.insert(app.slug.clone(), "admin".into());
        }
    }
    Ok(resolved)
}

fn pick_highest_role(candidates: &[String], ordered_roles: &[String]) -> Option<String> {
    candidates
        .iter()
        .max_by(|a, b| {
            let ra = ordered_roles
                .iter()
                .position(|r| r == *a)
                .map_or(0, |i| i + 1);
            let rb = ordered_roles
                .iter()
                .position(|r| r == *b)
                .map_or(0, |i| i + 1);
            ra.cmp(&rb).then_with(|| a.cmp(b))
        })
        .cloned()
}

async fn load_all_apps(conn: &Connection) -> Result<Vec<AppRecord>> {
    let mut rows = conn
        .query(
            "SELECT slug, name, tagline, kind, visibility, status, url, health_url, \
             mcp_resource, repo_url, usage_md, roles_json, tags_json, owner_sub, \
             health_status, health_checked_at, usage_count, last_used_at, created_at, updated_at, owner_iss, review_since \
             FROM apps ORDER BY visibility DESC, name ASC",
            (),
        )
        .await?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        out.push(row_to_app(&row)?);
    }
    Ok(out)
}

async fn load_app(conn: &Connection, slug: &str) -> Result<Option<AppRecord>> {
    let mut rows = conn
        .query(
            "SELECT slug, name, tagline, kind, visibility, status, url, health_url, \
             mcp_resource, repo_url, usage_md, roles_json, tags_json, owner_sub, \
             health_status, health_checked_at, usage_count, last_used_at, created_at, updated_at, owner_iss, review_since \
             FROM apps WHERE slug = ?1",
            [slug],
        )
        .await?;
    match rows.next().await? {
        Some(row) => Ok(Some(row_to_app(&row)?)),
        None => Ok(None),
    }
}

fn row_to_app(row: &turso::Row) -> Result<AppRecord> {
    let roles_json: String = row.get(11)?;
    let tags_json: String = row.get(12)?;
    Ok(AppRecord {
        slug: row.get(0)?,
        name: row.get(1)?,
        tagline: row.get(2)?,
        kind: row.get(3)?,
        visibility: row.get(4)?,
        status: row.get(5)?,
        url: row.get(6)?,
        health_url: row.get(7)?,
        mcp_resource: row.get(8)?,
        repo_url: row.get(9)?,
        usage_md: row.get(10)?,
        roles: serde_json::from_str(&roles_json).unwrap_or_default(),
        tags: serde_json::from_str(&tags_json).unwrap_or_default(),
        owner_sub: row.get(13)?,
        health_status: row.get(14)?,
        health_checked_at: row.get(15)?,
        usage_count: row.get(16)?,
        last_used_at: row.get(17)?,
        created_at: row.get(18)?,
        updated_at: row.get(19)?,
        owner_iss: row.get(20)?,
        review_since: row.get(21)?,
        my_role: None,
        has_access: false,
    })
}

async fn load_all_bundles(conn: &Connection) -> Result<Vec<Bundle>> {
    let mut rows = conn
        .query(
            "SELECT slug, name, description, updated_at FROM bundles ORDER BY name ASC",
            (),
        )
        .await?;
    let mut bundles = Vec::new();
    while let Some(row) = rows.next().await? {
        bundles.push(Bundle {
            slug: row.get(0)?,
            name: row.get(1)?,
            description: row.get(2)?,
            apps: Vec::new(),
            updated_at: row.get(3)?,
        });
    }
    drop(rows);

    let mut m_rows = conn
        .query(
            "SELECT bundle_slug, app_slug, role FROM bundle_apps ORDER BY bundle_slug, app_slug",
            (),
        )
        .await?;
    let mut map: HashMap<String, Vec<BundleAppMapping>> = HashMap::new();
    while let Some(row) = m_rows.next().await? {
        let b: String = row.get(0)?;
        map.entry(b).or_default().push(BundleAppMapping {
            app_slug: row.get(1)?,
            role: row.get(2)?,
        });
    }
    for b in &mut bundles {
        if let Some(items) = map.remove(&b.slug) {
            b.apps = items;
        }
    }
    Ok(bundles)
}

async fn bundle_exists(conn: &Connection, slug: &str) -> Result<bool> {
    let mut rows = conn
        .query("SELECT 1 FROM bundles WHERE slug = ?1", [slug])
        .await?;
    Ok(rows.next().await?.is_some())
}

async fn list_user_bundles(conn: &Connection, iss: &str, sub: &str) -> Result<Vec<String>> {
    let iss = iss.trim_end_matches('/');
    let mut rows = conn
        .query(
            "SELECT bundle_slug FROM user_bundles WHERE iss = ?1 AND sub = ?2 ORDER BY bundle_slug",
            (iss, sub),
        )
        .await?;
    let mut out = Vec::new();
    while let Some(row) = rows.next().await? {
        out.push(row.get(0)?);
    }
    Ok(out)
}

fn build_install_commands(app: &AppRecord) -> Option<InstallCommands> {
    if app.status != "live" {
        return None;
    }
    let mcp_url = if !app.mcp_resource.is_empty() {
        app.mcp_resource.clone()
    } else if app.kind == "external-mcp" && !app.url.is_empty() {
        app.url.clone()
    } else {
        return None;
    };
    let slug = &app.slug;
    Some(InstallCommands {
        claude_code: format!("claude mcp add --transport http {slug} {mcp_url}"),
        codex: format!("codex mcp add {slug} --url {mcp_url}"),
        opencode: format!(
            "opencode.json → mcp.servers.{slug} = {{ \"type\": \"remote\", \"url\": \"{mcp_url}\" }}"
        ),
        claude_desktop: format!(
            "Claude Desktop → Plugins → Add → Add custom connector → Name: {} · URL: {mcp_url}",
            app.name
        ),
        mcp_url,
    })
}

fn build_starter_prompt(
    components: &[String],
    name: &str,
    slug: &str,
    description: &str,
    hub_url: &str,
    connected_mcps: &[(String, String, String)],
) -> String {
    let has_mcp = components.iter().any(|c| c == "mcp");
    let has_internal_app = components.iter().any(|c| c == "internal-app");
    let has_website = components.iter().any(|c| c == "website");

    let stack_summary = components
        .iter()
        .map(|c| match c.as_str() {
            "mcp" => "MCP Service (Rust, Turso)",
            "internal-app" => "Internal App (Vite, shadcn/ui)",
            "website" => "Website / E-Commerce (Next.js, SEO)",
            other => other,
        })
        .collect::<Vec<_>>()
        .join(" + ");

    let mut out = format!(
        "Build a new app named '{name}' (slug: `{slug}`) using: {stack_summary}.\n\
         Goal: {description}\n\n"
    );

    if !connected_mcps.is_empty() {
        out.push_str(
            "Connected existing company MCP services (call ONLY via `/mcp` with user-delegated auth; never access their database directly):\n",
        );
        for (dep_name, dep_slug, dep_url) in connected_mcps {
            if dep_url.is_empty() {
                out.push_str(&format!("- {dep_name} (`{dep_slug}`)\n"));
            } else {
                out.push_str(&format!("- {dep_name} (`{dep_slug}`): {dep_url}\n"));
            }
        }
        out.push('\n');
    }

    out.push_str(
        "Before writing code, confirm access defaults with the owner:\n\
         - The creator is the app admin. Which other members should receive access?\n\
         - Which roles should the app expose (e.g. `viewer`, `editor`, `admin`) and are any routes public or restricted at the network layer (company IP / VPN)?\n\n\
         Requirements:\n",
    );

    let mut step = 1;
    if has_mcp {
        out.push_str(&format!(
            "{step}. **MCP Service (`mstack` Rust + Turso):** Start from `https://github.com/markustripp/mstack` (`services/template`) with `axum`, `rmcp 3.11` (`skills-fs`), embedded `turso 0.9`, multi-issuer JWKS auth (`src/kit/auth.rs`), zero-PII tool audit logging (`audit::begin`), automatic online `VACUUM INTO` backups, strict Clippy lints (`unwrap_used`/`expect_used`/`panic`/`todo = \"deny\"`), and `/health`. Enforce deny-by-default via `caller.role` (with local `members` fallback) and ship at least one `skills/<domain>/SKILL.md`.\n"
        ));
        step += 1;
    }

    if has_internal_app {
        if has_mcp {
            out.push_str(&format!(
                "{step}. **Internal App (`web/`, Vite + shadcn/ui):** In the same repo under `web/`, build a clean React + Vite + Tailwind v4 + `shadcn/ui` (`--base ui-sdk`) + TanStack Query UI. Start with a clean landing page explaining what '{name}' does and a Sign in button; once signed in with permission, show the app UI (or for MCP-first tools, status and 1-click Claude setup instructions). UI component order: (1) official `shadcn/ui` components first (via `shadcn` MCP / CLI), (2) vetted registries from `ui.shadcn.com/docs/directory`, (3) custom component only if nothing fits or explicitly requested. Always replace any hardcoded color classes (`bg-white`, `bg-zinc-*`, `#hex`) with semantic `shadcn/ui` tokens (`bg-background`, `bg-card`, `bg-primary`, `text-muted-foreground`, `border-border`) so `/theme.css` company colors work cleanly. Serve the built SPA directly from the Rust service via `src/kit/spa.rs` (same-origin `/auth/*` OAuth 2.1 PKCE cookies) and call `/mcp` with the signed-in user's token.\n"
            ));
        } else {
            out.push_str(&format!(
                "{step}. **Internal App (Vite + shadcn/ui):** Build a clean React + Vite + Tailwind v4 + `shadcn/ui` (`--base ui-sdk`) + TanStack Query UI following the 3-step `shadcn/ui` component order (official first, then shadcn directory registries, custom last) with semantic tokens only so `/theme.css` works cleanly. Authenticate via Better Auth OAuth 2.1 + PKCE and call existing internal `mstack` MCP services using the signed-in user's access token (never store long-lived admin API keys).\n"
            ));
        }
        step += 1;
    }

    if has_website {
        out.push_str(&format!(
            "{step}. **Website / E-Commerce (Next.js + SEO):** Build a fast Next.js (App Router, SSR/`'use cache'`, structured metadata/SEO, Tailwind + `shadcn/ui`) public storefront or website. Keep public read paths cached and fast, and connect any dynamic or editorial data cleanly to your `mstack` MCP backend.\n"
        ));
        step += 1;
    }

    out.push_str(&format!(
        "{step}. **Register in AI Hub:** Once deployed, update the private draft `{slug}` in AI Hub ({hub_url}/mcp) via `app_upsert` with `url`, `health_url`, `mcp_resource` (if MCP), `roles`, and `usage_md` (including example prompts & auth/access notes for reviewers), then ask a Hub admin to verify the MCP URL and activate it privately or publish it to the organization."
    ));
    out
}

fn authorize_access_request_resolution(
    is_admin: bool,
    owner_iss: &str,
    owner_sub: &str,
    caller_iss: &str,
    caller_sub: &str,
    req_iss: &str,
    req_sub: &str,
) -> Result<(), ErrorData> {
    if is_admin {
        return Ok(());
    }
    if owner_iss != caller_iss || owner_sub.is_empty() || owner_sub != caller_sub {
        return Err(refused(
            "Only a Hub admin or the app owner can resolve this access request.",
        ));
    }
    if caller_iss == req_iss && caller_sub == req_sub {
        return Err(refused(
            "App owners cannot approve or deny their own access request.",
        ));
    }
    Ok(())
}

fn validate_slug(raw: &str) -> Result<String, ErrorData> {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() || s.len() > 64 {
        return Err(refused("slug must be 1..64 characters."));
    }
    if !s
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        || s.starts_with('-')
        || s.ends_with('-')
    {
        return Err(refused(
            "slug must use lowercase letters, digits, and hyphens only.",
        ));
    }
    Ok(s)
}

fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in name.trim().to_ascii_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

fn normalize_list(items: Vec<String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for item in items {
        let t = item.trim().to_string();
        if !t.is_empty() && seen.insert(t.clone()) {
            out.push(t);
        }
    }
    out
}

#[cfg(test)]
mod ownership_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MIGRATIONS;

    pub(super) async fn test_db() -> (Db, PathBuf) {
        let dir = std::env::temp_dir().join(format!("mstack-hub-test-{}", Uuid::new_v4()));
        let db = Db::open(dir.join("hub.db").to_str().unwrap())
            .await
            .unwrap();
        db.migrate(MIGRATIONS).await.unwrap();
        (db, dir)
    }

    #[tokio::test]
    async fn roles_bundles_overrides_expiry_and_resources() {
        let (db, dir) = test_db().await;
        let conn = db.connect().unwrap();
        let now = Utc::now().to_rfc3339();

        // Seed two apps.
        conn.execute(
            "INSERT INTO apps (slug, name, tagline, kind, visibility, status, url, health_url, mcp_resource, repo_url, usage_md, roles_json, tags_json, owner_sub, created_at, updated_at) \
             VALUES ('headcode-www', 'Headcode WWW', 'Site CMS', 'mcp', 'public', 'live', 'https://headcodecms.com', 'https://api.headcodecms.com/health', 'https://api.headcodecms.com/mcp', '', '# Usage', '[\"viewer\",\"editor\",\"admin\"]', '[\"cms\"]', 'admin-1', ?1, ?1)",
            [now.as_str()],
        )
        .await
        .unwrap();
        conn.execute(
            "INSERT INTO apps (slug, name, tagline, kind, visibility, status, url, health_url, mcp_resource, repo_url, usage_md, roles_json, tags_json, owner_sub, created_at, updated_at) \
             VALUES ('shopify', 'Shopify', 'Store', 'external-mcp', 'public', 'live', 'https://shopify.dev/mcp', '', '', '', '', '[\"external\"]', '[\"commerce\"]', 'admin-1', ?1, ?1)",
            [now.as_str()],
        )
        .await
        .unwrap();

        // Resource discovery returns only internal MCP apps.
        let resources = list_live_mcp_resources(&conn).await.unwrap();
        assert_eq!(resources, vec!["https://api.headcodecms.com/mcp"]);

        // Create two bundles with different roles for headcode-www.
        conn.execute(
            "INSERT INTO bundles (slug, name, description, updated_at) VALUES ('marketing', 'Marketing', '', ?1), ('leads', 'Leads', '', ?1)",
            [now.as_str()],
        )
        .await
        .unwrap();
        conn.execute(
            "INSERT INTO bundle_apps (bundle_slug, app_slug, role) VALUES ('marketing', 'headcode-www', 'viewer'), ('leads', 'headcode-www', 'editor'), ('marketing', 'shopify', 'external')",
            (),
        )
        .await
        .unwrap();

        let iss = "https://auth.headcodecms.com/api/auth";
        let sub = "user-anna";

        // Assign both bundles -> highest role (`editor`) wins over `viewer`.
        conn.execute(
            "INSERT INTO user_bundles (iss, sub, bundle_slug, label, created_at) VALUES (?1, ?2, 'marketing', 'Anna', ?3), (?1, ?2, 'leads', 'Anna', ?3)",
            (iss, sub, now.as_str()),
        )
        .await
        .unwrap();

        let (app, role) =
            effective_role_for_resource(&conn, iss, sub, "https://api.headcodecms.com/mcp")
                .await
                .unwrap();
        assert_eq!(app.as_deref(), Some("headcode-www"));
        assert_eq!(role.as_deref(), Some("editor"));

        // Zero-PII usage counter increments and sets last_used_at.
        record_app_usage(&conn, "headcode-www").await.unwrap();
        record_app_usage(&conn, "headcode-www").await.unwrap();
        let tracked = load_app(&conn, "headcode-www").await.unwrap().unwrap();
        assert_eq!(tracked.usage_count, 2);
        assert!(tracked.last_used_at.is_some());

        // Explicit temporary allow grant (admin) overrides bundle.
        let future = (Utc::now() + Duration::hours(24)).to_rfc3339();
        conn.execute(
            "INSERT INTO grants (iss, sub, app_slug, role, effect, label, expires_at, created_at, created_by) \
             VALUES (?1, ?2, 'headcode-www', 'admin', 'allow', 'Anna', ?3, ?4, 'admin-1')",
            (iss, sub, future.as_str(), now.as_str()),
        )
        .await
        .unwrap();
        assert_eq!(
            effective_role(&conn, iss, sub, "headcode-www")
                .await
                .unwrap()
                .as_deref(),
            Some("admin")
        );

        // Expired grant falls back to bundle role (`editor`).
        let past = (Utc::now() - Duration::hours(1)).to_rfc3339();
        conn.execute(
            "UPDATE grants SET expires_at = ?1 WHERE iss = ?2 AND sub = ?3 AND app_slug = 'headcode-www'",
            (past.as_str(), iss, sub),
        )
        .await
        .unwrap();
        assert_eq!(
            effective_role(&conn, iss, sub, "headcode-www")
                .await
                .unwrap()
                .as_deref(),
            Some("editor")
        );

        // Explicit deny overrides bundles completely.
        conn.execute(
            "UPDATE grants SET effect = 'deny', expires_at = NULL WHERE iss = ?1 AND sub = ?2 AND app_slug = 'headcode-www'",
            (iss, sub),
        )
        .await
        .unwrap();
        assert_eq!(
            effective_role(&conn, iss, sub, "headcode-www")
                .await
                .unwrap(),
            None
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn slug_and_install_commands_work() {
        assert_eq!(slugify("PIM & Search v2!"), "pim-search-v2");
        assert!(validate_slug("headcode-www").is_ok());
        assert!(validate_slug("Bad Slug").is_err());

        let app = AppRecord {
            slug: "headcode-www".into(),
            name: "Headcode WWW".into(),
            tagline: "".into(),
            kind: "mcp".into(),
            visibility: "public".into(),
            status: "live".into(),
            url: "https://headcodecms.com".into(),
            health_url: "".into(),
            mcp_resource: "https://api.headcodecms.com/mcp".into(),
            repo_url: "".into(),
            usage_md: "".into(),
            roles: vec!["viewer".into(), "editor".into()],
            tags: vec![],
            owner_sub: "admin".into(),
            owner_iss: "issuer".into(),
            review_since: None,
            health_status: "up".into(),
            health_checked_at: None,
            usage_count: 0,
            last_used_at: None,
            created_at: "".into(),
            updated_at: "".into(),
            my_role: Some("editor".into()),
            has_access: true,
        };
        let cmd = build_install_commands(&app).unwrap();
        assert!(cmd.claude_code.contains("https://api.headcodecms.com/mcp"));
        assert!(cmd.codex.contains("headcode-www"));
    }

    #[test]
    fn starter_prompt_covers_new_components() {
        let components = vec![
            "mcp".to_string(),
            "internal-app".to_string(),
            "website".to_string(),
        ];
        let prompt = build_starter_prompt(
            &components,
            "Inventory Watch",
            "inventory-watch",
            "Track warehouse stock",
            "https://hub.headcodecms.com",
            &[(
                "Headcode CMS".to_string(),
                "headcode-cms".to_string(),
                "https://api.headcodecms.com/mcp".to_string(),
            )],
        );
        assert!(prompt.contains("MCP Service (Rust, Turso)"));
        assert!(prompt.contains("Internal App (Vite, shadcn/ui)"));
        assert!(prompt.contains("Website / E-Commerce (Next.js, SEO)"));
        assert!(prompt.contains("src/kit/spa.rs"));
        assert!(prompt.contains("https://hub.headcodecms.com/mcp"));
        assert!(prompt.contains("Headcode CMS"));
        assert!(prompt.contains("ui.shadcn.com/docs/directory"));
    }

    #[tokio::test]
    async fn legacy_apps_do_not_infer_an_issuer_from_a_matching_subject() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("legacy-{}", Uuid::new_v4()));
        let db = Db::open(&dir.join("hub.db").to_string_lossy()).await?;
        db.migrate(&MIGRATIONS[..4]).await?;
        let conn = db.connect()?;
        members::upsert_member(&conn, "issuer", "owner", Role::Editor, "", "test").await?;
        conn.execute(
            "INSERT INTO apps (slug,name,kind,visibility,status,owner_sub,created_at,updated_at)
            VALUES ('old','Old','mcp','private','live','owner','created','updated')",
            (),
        )
        .await?;
        conn.execute(
            "INSERT INTO access_requests (id,iss,sub,app_slug,requested_role,status,created_at)
            VALUES ('stale','issuer','revoked','old','viewer','pending','created')",
            (),
        )
        .await?;
        db.migrate(MIGRATIONS).await?;
        let app = load_app(&conn, "old").await?.unwrap();
        assert_eq!(app.review_since.as_deref(), Some("updated"));
        assert!(app.owner_iss.is_empty());
        let mut rows = conn
            .query("SELECT status FROM access_requests WHERE id = 'stale'", ())
            .await?;
        assert_eq!(rows.next().await?.unwrap().get::<String>(0)?, "denied");
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[tokio::test]
    async fn concurrent_decisions_have_one_winner_and_one_consistent_grant() -> Result<()> {
        let (db, dir) = test_db().await;
        let conn = db.connect()?;
        let hub = Hub {
            db,
            data_dir: dir.clone(),
            base_url: "local".into(),
            internal_secret: String::new(),
            skills: None,
        };
        members::upsert_member(&conn, "issuer", "admin", Role::Admin, "", "test").await?;
        members::upsert_member(&conn, "issuer", "user", Role::Editor, "", "test").await?;
        conn.execute(
            "INSERT INTO apps (slug,name,kind,visibility,status,created_at,updated_at)
            VALUES ('app','Demo','mcp','public','live','now','now')",
            (),
        )
        .await?;
        conn.execute(
            "INSERT INTO access_requests (id,iss,sub,app_slug,requested_role,status,created_at)
            VALUES ('req','issuer','user','app','editor','pending','now')",
            (),
        )
        .await?;
        let decide = |decision: &str| {
            let (mut parts, _) = ::http::Request::new(()).into_parts();
            parts.extensions.insert(Caller {
                iss: "issuer".into(),
                sub: "admin".into(),
                role: None,
                client_id: None,
            });
            hub.access_request_resolve(
                Extension(parts),
                Parameters(AccessRequestResolveParams {
                    request_id: "req".into(),
                    decision: decision.into(),
                    note: String::new(),
                    expires_in_hours: None,
                }),
            )
        };
        let (approve, deny) = tokio::join!(decide("approve"), decide("deny"));
        assert_ne!(approve.is_ok(), deny.is_ok());
        let mut rows = conn
            .query("SELECT status FROM access_requests WHERE id = 'req'", ())
            .await?;
        let status: String = rows.next().await?.unwrap().get(0)?;
        assert_eq!(
            status,
            if approve.is_ok() {
                "approved"
            } else {
                "denied"
            }
        );
        assert_eq!(
            effective_role(&conn, "issuer", "user", "app")
                .await?
                .as_deref(),
            approve.is_ok().then_some("editor")
        );
        assert!(decide("approve").await.is_err());
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn owner_can_resolve_others_but_not_own_access_request() {
        let iss = "https://auth.example.com/api/auth";
        assert!(
            authorize_access_request_resolution(
                false,
                "different",
                "owner-1",
                iss,
                "owner-1",
                iss,
                "user-1"
            )
            .is_err()
        );
        assert!(
            authorize_access_request_resolution(
                true, iss, "owner-1", iss, "admin-1", iss, "user-1"
            )
            .is_ok()
        );
        assert!(
            authorize_access_request_resolution(
                false, iss, "owner-1", iss, "owner-1", iss, "user-1"
            )
            .is_ok()
        );
        assert!(
            authorize_access_request_resolution(
                false, iss, "owner-1", iss, "owner-1", iss, "owner-1"
            )
            .is_err()
        );
        assert!(
            authorize_access_request_resolution(
                false, iss, "owner-1", iss, "other-2", iss, "user-1"
            )
            .is_err()
        );
        assert!(
            authorize_access_request_resolution(false, iss, "", iss, "other-2", iss, "user-1")
                .is_err()
        );
    }
}
