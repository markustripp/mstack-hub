use std::{
    collections::{BTreeSet, HashMap},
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
use sqlx::{PgConnection, Postgres, Transaction};
use uuid::Uuid;

use crate::hub::types::*;
use crate::kit::{
    audit::{AccessKind, ApprovalMode, ToolCall},
    auth::{self, Caller},
    db::Db,
    events,
    mcp::{internal, refused},
    members::{self, MemberUpdate, Role},
};

const SERVICE_NAME: &str = "mstack-hub";

pub mod http;
pub mod types;

pub const MIGRATION_SQL: &str = "
ALTER TABLE members ADD COLUMN suspended BOOLEAN NOT NULL DEFAULT false;

CREATE TABLE apps (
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
    roles TEXT[] NOT NULL DEFAULT '{}',
    tags TEXT[] NOT NULL DEFAULT '{}',
    owner_sub TEXT NOT NULL DEFAULT '',
    owner_iss TEXT NOT NULL DEFAULT '',
    usage_count BIGINT NOT NULL DEFAULT 0,
    last_used_at TEXT,
    review_since TEXT,
    development_json JSONB,
    health_status TEXT NOT NULL DEFAULT 'unknown',
    health_checked_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_apps_visibility ON apps (visibility, status);
CREATE UNIQUE INDEX idx_live_mcp_resource ON apps (mcp_resource)
    WHERE kind='mcp' AND status='live' AND mcp_resource<>'';
CREATE INDEX idx_app_owner ON apps (owner_iss, owner_sub);

CREATE TABLE bundles (
    slug TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL
);

CREATE TABLE bundle_apps (
    bundle_slug TEXT NOT NULL REFERENCES bundles(slug) ON DELETE CASCADE,
    app_slug TEXT NOT NULL REFERENCES apps(slug) ON DELETE CASCADE,
    role TEXT NOT NULL,
    PRIMARY KEY (bundle_slug, app_slug)
);

CREATE TABLE user_bundles (
    iss TEXT NOT NULL,
    sub TEXT NOT NULL,
    bundle_slug TEXT NOT NULL REFERENCES bundles(slug) ON DELETE CASCADE,
    label TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    PRIMARY KEY (iss, sub, bundle_slug)
);

CREATE TABLE grants (
    iss TEXT NOT NULL,
    sub TEXT NOT NULL,
    app_slug TEXT NOT NULL REFERENCES apps(slug) ON DELETE CASCADE,
    role TEXT NOT NULL DEFAULT '',
    effect TEXT NOT NULL CHECK (effect IN ('allow', 'deny')),
    label TEXT NOT NULL DEFAULT '',
    expires_at TEXT,
    created_at TEXT NOT NULL,
    created_by TEXT NOT NULL,
    PRIMARY KEY (iss, sub, app_slug)
);

CREATE TABLE access_requests (
    id TEXT PRIMARY KEY,
    iss TEXT NOT NULL,
    sub TEXT NOT NULL,
    requester_label TEXT NOT NULL DEFAULT '',
    -- Decisions are retained after app deletion.
    app_slug TEXT NOT NULL,
    requested_role TEXT NOT NULL,
    reason TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL CHECK (status IN ('pending', 'approved', 'denied')),
    resolved_by TEXT,
    resolved_at TEXT,
    resolution_note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);
CREATE INDEX idx_access_requests_status ON access_requests (status, created_at DESC);

CREATE TABLE invite_bundles (
    invite_id TEXT NOT NULL REFERENCES invites(id) ON DELETE CASCADE,
    bundle_slug TEXT NOT NULL REFERENCES bundles(slug) ON DELETE CASCADE,
    PRIMARY KEY (invite_id, bundle_slug)
);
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
    pub internal_secret: String,
    pub skills: Option<Arc<SkillCatalog>>,
}

struct Access<'a> {
    caller: &'a Caller,
    role: Option<Role>,
    call: ToolCall,
    write: bool,
    tx: Transaction<'static, Postgres>,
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

    async fn run<T>(
        mut self,
        work: impl AsyncFnOnce(&mut PgConnection) -> Result<T>,
    ) -> Result<T, ErrorData> {
        self.call
            .run(async {
                if self.write {
                    // Only callers that passed require() can queue for a write. Recheck
                    // membership in case another admin revoked access while we waited.
                    lock_catalog(&mut self.tx).await.map_err(internal)?;
                    let current = membership(&mut self.tx, &self.caller.iss, &self.caller.sub)
                        .await
                        .map_err(internal)?;
                    if current != self.role.map(|role| (role, false)) {
                        return Err(refused("Hub membership changed. Retry the request."));
                    }
                }
                let value = work(&mut self.tx)
                    .await
                    .map_err(|error| error.downcast::<ErrorData>().unwrap_or_else(internal))?;
                self.tx.commit().await.map_err(internal)?;
                if self.write {
                    events::wake();
                }
                Ok(value)
            })
            .await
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
        let (caller, is_admin, hub_role) = (access.caller, access.is_admin(), access.role);
        access
            .run(async |conn| {
                let records = catalog_apps(conn, caller, is_admin).await?;
                let role_map = effective_roles_for_user(conn, caller).await?;

                let setup = if params.include_setup {
                    Some(build_setup(conn, caller, hub_role, &records, &role_map).await?)
                } else {
                    None
                };
                let vis_filter = params.visibility.as_deref().map(str::trim);
                let kind_filter = params.kind.as_deref().map(str::trim);
                let tag_filter = params.tag.as_deref().map(|t| t.trim().to_ascii_lowercase());

                let mut apps = Vec::new();
                for app in records {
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
                Ok(Json(AppsList { apps, setup }))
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
            .run(async |conn| {
                let Some(mut app) = load_app(conn, &params.slug).await? else {
                    return Err(refused(format!("App '{}' not found.", params.slug)).into());
                };
                if !app.visible_to(caller, is_admin) {
                    return Err(refused(format!("App '{}' not found.", params.slug)).into());
                }
                let my_role = effective_role(conn, &caller.iss, &caller.sub, &app.slug).await?;
                app.has_access = my_role.is_some();
                app.my_role = my_role;
                let install_commands = build_install_commands(&app);
                let mut development = if is_admin || app.owned_by(caller) {
                    load_development(conn, &app.slug).await?
                } else {
                    None
                };
                // A new owner may not see the original owner's private services.
                if !is_admin && let Some(dev) = &mut development {
                    for slug in std::mem::take(&mut dev.connected_mcps) {
                        if load_app(conn, &slug)
                            .await?
                            .is_some_and(|service| service.visible_to(caller, false))
                        {
                            dev.connected_mcps.push(slug);
                        }
                    }
                }
                Ok(Json(AppDetail {
                    app,
                    development,
                    install_commands,
                }))
            })
            .await
    }

    #[tool(
        description = "Record a pull request or operator-confirmed outcome for a guided app. Owners submit in_review. Admins report changes_requested, merged, deployment_failed or deployed. Does not run Git, deploy or publish."
    )]
    async fn app_development_update(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<DevelopmentUpdate>,
    ) -> Result<Json<OkResult>, ErrorData> {
        let access = self
            .access(&parts, "app_development_update", AccessKind::Write)
            .await?
            .with_target(&params.slug);
        access.require(Role::Editor, "update development status")?;
        let (caller, is_admin) = (access.caller, access.is_admin());
        access
            .run(async |conn| {
                let app = load_app(conn, &params.slug)
                    .await?
                    .filter(|a| is_admin || a.owned_by(caller))
                    .ok_or_else(|| refused("Only the owner or a Hub admin can submit changes."))?;
                let mut dev = load_development(conn, &app.slug)
                    .await?
                    .ok_or_else(|| refused("This app has no development record."))?;
                let pr = params.pull_request.trim();
                if params.stage == Stage::InReview {
                    let url = reqwest::Url::parse(pr)
                        .map_err(|_| refused("Invalid pull request URL."))?;
                    if !pr.starts_with("https://")
                        || url.scheme() != "https"
                        || !url.username().is_empty()
                        || url.password().is_some()
                        || url.query().is_some()
                        || url.fragment().is_some()
                        || url.path() == "/"
                    {
                        return Err(refused(
                            "Use an HTTPS pull request URL without credentials, query or fragment.",
                        )
                        .into());
                    }
                    if matches!(dev.stage, Stage::InReview | Stage::Merged) {
                        return Err(refused("Resolve the current submission first.").into());
                    }
                    dev.pull_request = Some(pr.into());
                } else {
                    if !is_admin || dev.pull_request.as_deref() != Some(pr) {
                        return Err(
                            refused("A Hub admin must confirm the current pull request.").into(),
                        );
                    }
                    match (dev.stage, params.stage) {
                        (Stage::InReview, Stage::Merged | Stage::ChangesRequested) => (),
                        (Stage::Merged | Stage::DeploymentFailed, Stage::DeploymentFailed) => (),
                        (Stage::Merged | Stage::DeploymentFailed, Stage::Deployed) => {
                            let sha = params.revision.as_deref().unwrap_or_default();
                            if !matches!(sha.len(), 40 | 64)
                                || !sha.bytes().all(|b| b.is_ascii_hexdigit())
                            {
                                return Err(refused("Supply the full deployed commit hash.").into());
                            }
                            dev.deployed_revision = Some(sha.into());
                        }
                        _ => return Err(refused("Invalid development status change.").into()),
                    }
                }
                dev.stage = params.stage;
                sqlx::query("UPDATE apps SET development_json = $1 WHERE slug = $2")
                    .bind(sqlx::types::Json(&dev))
                    .bind(&app.slug)
                    .execute(&mut *conn)
                    .await?;
                members::audit(
                    conn,
                    &caller.sub,
                    "app_development_update",
                    json!({"slug":app.slug,"stage":dev.stage,"revision":dev.deployed_revision}),
                )
                .await?;
                Ok(Json(OkResult { ok: true }))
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
            .run(async |conn| {
                let slug = validate_slug(&params.slug)?;
                let name = params.name.trim().to_string();
                if name.is_empty() {
                    return Err(refused("App name cannot be empty.").into());
                }
                if !VALID_KINDS.contains(&params.kind.as_str()) {
                    return Err(refused(format!("Invalid kind '{}'. Use one of: {}.", params.kind, VALID_KINDS.join(", "))).into());
                }

                let existing = load_app(conn, &slug).await?;

                let visibility = match params.visibility.as_deref() {
                    Some(v) => {
                        if !VALID_VISIBILITIES.contains(&v) {
                            return Err(refused("Visibility must be 'private' or 'public'.").into());
                        }
                        v.to_string()
                    }
                    None => existing.as_ref().map(|e| e.visibility.clone()).unwrap_or_else(|| "private".into()),
                };

                let status = match params.status.as_deref() {
                    Some(s) => {
                        if !VALID_STATUSES.contains(&s) {
                            return Err(refused("Status must be 'draft', 'live', or 'deprecated'.").into());
                        }
                        s.to_string()
                    }
                    None => existing
                        .as_ref()
                        .map(|e| e.status.clone())
                        .unwrap_or_else(|| if visibility == "public" { "live".into() } else { "draft".into() }),
                };

                let mut roles = normalize_list(params.roles);
                if params.kind != "external-mcp" && !roles.iter().any(|r| r == "admin") {
                    roles.push("admin".into());
                }
                let tags = normalize_list(params.tags);
                let now = Utc::now().to_rfc3339();

                let mcp_resource = params.mcp_resource.trim().trim_end_matches('/').to_string();
                let url = params.url.trim().to_string();
                let health_url = params.health_url.trim().to_string();
                let repo_url = params.repo_url.trim().to_string();
                let tagline = params.tagline.trim().to_string();

                if !is_admin {
                    if visibility == "public" || existing.as_ref().is_some_and(|app| !app.private_owner(caller)) {
                        return Err(refused("Only Hub admins can edit public apps or another user's draft.").into());
                    }
                    // A self-declared URL must never mint an admin token for another service.
                    if status == "live"
                        && !existing
                            .as_ref()
                            .is_some_and(|app| app.status == "live" && app.mcp_resource == mcp_resource && app.health_url == health_url && app.kind == params.kind)
                    {
                        return Err(refused("Save as a draft. A Hub admin must activate the resource.").into());
                    }
                }
                if status == "live" && params.kind == "mcp" {
                    check_resource(conn, &slug, &mcp_resource).await?;
                }
                let mut app: AppRecord = sqlx::query_as(
                    "INSERT INTO apps (
                            slug, name, tagline, kind, visibility, status, url, health_url,
                            mcp_resource, repo_url, usage_md, roles, tags, owner_sub,
                            created_at, updated_at, owner_iss, review_since
                         ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $15, $16, CASE WHEN $6 = 'live' THEN $15 END)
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
                            roles = excluded.roles,
                            tags = excluded.tags,
                            updated_at = excluded.updated_at RETURNING *",
                )
                .bind(&slug)
                .bind(&name)
                .bind(&tagline)
                .bind(&params.kind)
                .bind(&visibility)
                .bind(&status)
                .bind(&url)
                .bind(&health_url)
                .bind(&mcp_resource)
                .bind(&repo_url)
                .bind(&params.usage_md)
                .bind(&roles)
                .bind(&tags)
                .bind(&caller.sub)
                .bind(&now)
                .bind(&caller.iss)
                .fetch_one(&mut *conn)
                .await?;
                members::audit(
                    conn,
                    &caller.sub,
                    "app_upsert",
                    json!({ "slug": slug, "kind": params.kind, "visibility": visibility, "status": status }),
                )
                .await?;
                events::emit(
                    conn,
                    &self.base_url,
                    "hub.app.upserted",
                    Some(&caller.sub),
                    json!({ "slug": slug, "kind": params.kind, "visibility": visibility, "status": status }),
                )
                .await?;

                let my_role = effective_role(conn, &caller.iss, &caller.sub, &app.slug).await?;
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
            .run(async |conn| {
                if !VALID_VISIBILITIES.contains(&params.visibility.as_str()) {
                    return Err(refused("Visibility must be 'private' or 'public'.").into());
                }
                if let Some(ref s) = params.status
                    && !VALID_STATUSES.contains(&s.as_str())
                {
                    return Err(refused("Status must be 'draft', 'live', or 'deprecated'.").into());
                }

                let Some(existing) = load_app(conn, &params.slug).await? else {
                    return Err(refused(format!("App '{}' not found.", params.slug)).into());
                };
                let next_status = params.status.unwrap_or_else(|| {
                    if params.visibility == "public" && existing.status == "draft" {
                        "live".into()
                    } else {
                        existing.status.clone()
                    }
                });
                let now = Utc::now().to_rfc3339();

                if next_status == "live" && existing.kind == "mcp" {
                    check_resource(conn, &params.slug, &existing.mcp_resource).await?;
                }
                let mut app: AppRecord = sqlx::query_as(
                    "UPDATE apps SET visibility = $1, status = $2, updated_at = $3,
                        review_since = CASE WHEN status <> 'live' AND $2 = 'live' THEN $3 ELSE review_since END
                     WHERE slug = $4 RETURNING *"
                )
                .bind(&params.visibility)
                .bind(&next_status)
                .bind(&now)
                .bind(&params.slug)
                .fetch_one(&mut *conn).await?;
                members::audit(
                    conn,
                    &caller.sub,
                    "app_publish",
                    json!({ "slug": params.slug, "visibility": params.visibility, "status": next_status }),
                )
                .await?;
                events::emit(
                    conn,
                    &self.base_url,
                    "hub.app.published",
                    Some(&caller.sub),
                    json!({ "slug": params.slug, "visibility": params.visibility, "status": next_status }),
                )
                .await?;

                let my_role = effective_role(conn, &caller.iss, &caller.sub, &app.slug)
                    .await?;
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
        access
            .run(async |conn| {
                let iss = params.iss.as_deref().unwrap_or(&caller.iss).trim_end_matches('/');
                let sub = params.sub.trim();

                let app = load_app(conn, &params.slug).await?.ok_or_else(|| refused("App not found."))?;
                if !is_admin && !app.owned_by(caller) {
                    return Err(refused("Only the current owner or a Hub admin can transfer this app.").into());
                }
                if app.has_owner(iss, sub) {
                    return Err(refused("This member already owns the app.").into());
                }
                require_active_member(conn, iss, sub).await?;
                if app.kind != "external-mcp"
                    && sqlx::query("SELECT 1 FROM grants WHERE app_slug=$1 AND iss=$2 AND sub=$3 AND effect='deny'
                        AND (expires_at IS NULL OR expires_at::timestamptz > CURRENT_TIMESTAMP)")
                        .bind(&app.slug)
                        .bind(iss)
                        .bind(sub)
                        .fetch_optional(&mut *conn)
                        .await?
                        .is_some()
                {
                    return Err(refused("Access is denied for this member. A Hub admin must review the denial first.").into());
                }
                sqlx::query("UPDATE apps SET owner_iss=$1,owner_sub=$2,updated_at=$3 WHERE slug=$4")
                    .bind(iss)
                    .bind(sub)
                    .bind(Utc::now().to_rfc3339())
                    .bind(&app.slug)
                    .execute(&mut *conn)
                    .await?;
                members::audit(
                    conn,
                    &caller.sub,
                    "app_transfer_ownership",
                    json!({
                        "slug": app.slug, "actor_iss": caller.iss,
                        "from": {"iss": app.owner_iss, "sub": app.owner_sub},
                        "to": {"iss": iss, "sub": sub}
                    }),
                )
                .await?;
                Ok(Json(OkResult { ok: true }))
            })
            .await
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
            .run(async |conn| {
                let Some(existing) = load_app(conn, &params.slug).await? else {
                    return Err(refused(format!("App '{}' not found.", params.slug)).into());
                };
                if !is_admin && !existing.private_owner(caller) {
                    return Err(refused("Only hub admins can delete public apps.").into());
                }

                sqlx::query(
                    "UPDATE access_requests SET status = 'denied', resolved_by = $2, resolved_at = $3, resolution_note = 'App deleted' WHERE app_slug = $1 AND status = 'pending'",
                )
                .bind(&params.slug)
                .bind(&caller.sub)
                .bind(Utc::now().to_rfc3339())
                .execute(&mut *conn)
                .await?;
                sqlx::query("DELETE FROM apps WHERE slug = $1").bind(&params.slug).execute(&mut *conn).await?;
                members::audit(conn, &caller.sub, "app_delete", json!({ "slug": params.slug })).await?;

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
            .run(async |conn| {
                let apps = catalog_apps(conn, caller, false).await?;
                let role_map = effective_roles_for_user(conn, caller).await?;
                Ok(Json(
                    build_setup(conn, caller, hub_role, &apps, &role_map).await?,
                ))
            })
            .await
    }

    #[tool(
        description = "Create a private draft and starter prompt. Use business for a local interactive mockup, infrastructure for a full service. Selecting MCPs grants no access."
    )]
    async fn create_app_prompt(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(params): Parameters<CreateAppPromptParams>,
    ) -> Result<Json<CreateAppPromptResult>, ErrorData> {
        let kind = if params.register_draft {
            AccessKind::Write
        } else {
            AccessKind::Read
        };
        let access = self.access(&parts, "create_app_prompt", kind).await?;
        access.require(Role::Editor, "generate app starter prompts")?;
        let (caller, is_admin) = (access.caller, access.is_admin());
        access
            .run(async |conn| {
                let mut raw_components = normalize_list(params.components);
                if raw_components.is_empty() {
                    let kind = params.kind.as_deref().map(str::trim).filter(|s| !s.is_empty());
                    raw_components.push(kind.unwrap_or("mcp").to_string());
                }
                let mut mode = params.mode;
                let wants_service = mode == Some(AppMode::Infrastructure) || (mode.is_none() && raw_components.iter().any(|c| c == "mcp"));
                if wants_service && !is_admin {
                    let bundles = list_user_bundles(conn, &caller.iss, &caller.sub).await?;
                    if !infrastructure_bundle(&bundles) {
                        if mode.is_some() {
                            return Err(refused("Ask a Hub admin for infrastructure access.").into());
                        }
                        // Older clients request MCP by default. Give members the prototype path.
                        mode = Some(AppMode::Business);
                    }
                }
                if mode.is_some() {
                    raw_components = vec!["mcp".into()];
                }
                let mut normalized = Vec::new();
                for c in &raw_components {
                    let mapped = match c.as_str() {
                        "mcp" => {
                            normalized.push("internal-app");
                            "mcp"
                        }
                        "internal-app" | "claude-app" => "internal-app",
                        "website" | "webapp" => "website",
                        _ => {
                            return Err(refused(format!("Invalid component '{c}'. Use any combination of 'mcp', 'internal-app', and 'website'.")).into());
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
                let primary_kind = if ordered.iter().any(|c| c == "mcp") { "mcp".to_string() } else { "webapp".to_string() };

                let name = params.name.trim();
                if name.is_empty() {
                    return Err(refused("name cannot be empty.").into());
                }
                let slug = slugify(name);
                if slug.is_empty() {
                    return Err(refused("name must contain at least one letter or digit.").into());
                }

                let mut connected_details = Vec::new();
                for dep_slug in normalize_list(params.connected_mcps) {
                    let dep = load_app(conn, &dep_slug)
                        .await?
                        .filter(|a| a.status == "live" && matches!(a.kind.as_str(), "mcp" | "external-mcp") && !a.mcp_resource.is_empty() && a.visible_to(caller, is_admin))
                        .ok_or_else(|| refused("Selected MCP is unavailable."))?;
                    connected_details.push((dep.name, dep.slug, dep.mcp_resource));
                }

                let mut registered_draft = false;
                if params.register_draft {
                    let now = Utc::now().to_rfc3339();
                    let default_roles = vec!["viewer", "editor", "admin"];
                    let dev = mode.map(|mode| Development {
                        mode,
                        connected_mcps: connected_details.iter().map(|(_, slug, _)| slug.clone()).collect(),
                        stage: Stage::Draft,
                        pull_request: None,
                        deployed_revision: None,
                    });

                    registered_draft = sqlx::query(
                        "INSERT INTO apps (
                                slug, name, tagline, kind, visibility, status, url, health_url,
                                mcp_resource, repo_url, usage_md, roles, tags, owner_sub,
                                created_at, updated_at, owner_iss, development_json
                             ) VALUES ($1, $2, $3, $4, 'private', 'draft', '', '', '', '', '', $5, $6, $7, $8, $8, $9, $10) ON CONFLICT (slug) DO NOTHING",
                    )
                    .bind(&slug)
                    .bind(name)
                    .bind(params.description.trim())
                    .bind(&primary_kind)
                    .bind(default_roles)
                    .bind(&ordered)
                    .bind(&caller.sub)
                    .bind(&now)
                    .bind(&caller.iss)
                    .bind(dev.map(sqlx::types::Json))
                    .execute(&mut *conn)
                    .await?.rows_affected() == 1;
                    if !registered_draft && mode.is_some() {
                        return Err(refused("This name is taken. Choose a different app name.").into());
                    }
                }

                let prompt = if mode == Some(AppMode::Business) {
                    let mut prompt = format!(
                        "Use the mstack-prototype skill from markustripp/mstack (skills/mstack-prototype/SKILL.md).\n\
                         Create a clickable local prototype for '{name}' (slug: {slug}).\nGoal: {}\n\n\
                         Use Vite, React and shadcn/ui with synthetic data only. Mock all connections locally. \
                         No live calls, credentials, Rust build, database, Git changes or deployment. \
                         Show the working UI first and wait for feedback.\n",
                        params.description.trim()
                    );
                    for (service, slug, _) in &connected_details {
                        prompt.push_str(&format!("- Simulate {service} ({slug})\n"));
                    }
                    prompt
                } else {
                    let mut prompt = build_starter_prompt(&ordered, name, &slug, params.description.trim(), &self.base_url, &connected_details);
                    if mode == Some(AppMode::Infrastructure) {
                        prompt.push_str("\nAlways include a web interface. At minimum, show how to connect to Claude.");
                        prompt.push_str("\nStop after local verification. Wait for submission and deployment approval.");
                    }
                    prompt
                };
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
            .run(async |conn| {
                let existing = load_app(conn, &params.slug)
                    .await?
                    .ok_or_else(|| refused(format!("App '{}' not found.", params.slug)))?;
                if !is_admin && !existing.owned_by(caller) {
                    return Err(refused(
                        "Only a Hub admin or the app owner can mark this app active.",
                    )
                    .into());
                }
                let now = Utc::now().to_rfc3339();
                let mut updated: AppRecord = sqlx::query_as(
                    "UPDATE apps SET review_since = $1, updated_at = $1 WHERE slug = $2 RETURNING *",
                )
                .bind(&now)
                .bind(&params.slug)
                .fetch_one(&mut *conn)
                .await?;
                updated.my_role =
                    effective_role(conn, &caller.iss, &caller.sub, &updated.slug).await?;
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
            .run(async |conn| {
                let Some(app) = load_app(conn, &params.app_slug).await? else {
                    return Err(refused(format!("App '{}' not found.", params.app_slug)).into());
                };
                if app.visibility != "public" && !is_admin {
                    return Err(refused(format!("App '{}' is not public.", params.app_slug)).into());
                }
                if app.owner_admin(&caller.iss, &caller.sub) {
                    return Err(refused("The app owner already has admin access.").into());
                }
                let requested_role = params.requested_role.trim().to_string();
                if requested_role.is_empty() {
                    return Err(refused("requested_role cannot be empty.").into());
                }
                if !app.roles.is_empty() && !app.roles.iter().any(|r| r == &requested_role) {
                    return Err(refused(format!(
                        "Role '{}' is not valid for '{}'. Allowed roles: {}.",
                        requested_role,
                        app.slug,
                        app.roles.join(", ")
                    ))
                    .into());
                }

                let id = Uuid::new_v4().to_string();
                let now = Utc::now().to_rfc3339();
                let label = params.requester_label.trim().to_string();
                let reason = params.reason.trim().to_string();

                let request = sqlx::query_as(
                    "INSERT INTO access_requests (
                            id, iss, sub, requester_label, app_slug, requested_role, reason, status, created_at
                         ) VALUES ($1, $2, $3, $4, $5, $6, $7, 'pending', $8) RETURNING *",
                )
                .bind(&id)
                .bind(&caller.iss)
                .bind(&caller.sub)
                .bind(&label)
                .bind(&app.slug)
                .bind(&requested_role)
                .bind(&reason)
                .bind(&now)
                .fetch_one(&mut *conn)
                .await?;
                events::emit(
                    conn,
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
                .await?;

                Ok(Json(request))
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
            .run(async |conn| {
                let filter = params.status.as_deref().unwrap_or_default().trim();
                let requests = sqlx::query_as(
                    "SELECT r.id, r.iss, r.sub, r.requester_label, r.app_slug, r.requested_role, r.reason, \
                         r.status, r.resolved_by, r.resolved_at, r.resolution_note, r.created_at \
                         FROM access_requests r LEFT JOIN apps a ON a.slug = r.app_slug AND a.created_at <= r.created_at \
                         WHERE ($1 OR (r.iss = $2 AND r.sub = $3) OR (a.owner_iss = $2 AND a.owner_sub = $3)) \
                           AND ($4 = '' OR r.status = $4) \
                         ORDER BY (r.status = 'pending') DESC, r.created_at DESC LIMIT 200",
                )
                .bind(is_admin)
                .bind(&caller.iss)
                .bind(&caller.sub)
                .bind(filter)
                .fetch_all(&mut *conn)
                .await?;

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
            .run(async |conn| {
                let new_status = match params.decision.as_str() {
                    "approve" => "approved",
                    "deny" => "denied",
                    _ => return Err(refused("decision must be 'approve' or 'deny'.").into()),
                };

                let request: AccessRequest = sqlx::query_as("SELECT * FROM access_requests WHERE id = $1")
                    .bind(&params.request_id)
                    .fetch_optional(&mut *conn).await?
                    .ok_or_else(|| refused("Access request not found."))?;
                let AccessRequest { id: req_id, iss, sub, requester_label, app_slug, requested_role, .. } = request;

                let now = Utc::now();
                let now_str = now.to_rfc3339();
                let expires_at = params.expires_in_hours.map(|h| (now + Duration::hours(h.clamp(1, 24 * 365))).to_rfc3339());
                let note = params.note.trim().to_string();

                let app = load_app(conn, &app_slug).await?.ok_or_else(|| refused("App not found."))?;
                authorize_access_request_resolution(is_admin, &app.owner_iss, &app.owner_sub, &caller.iss, &caller.sub, &iss, &sub)?;
                if new_status == "approved" && app.owner_admin(&iss, &sub) {
                    return Err(refused("The app owner already has admin access.").into());
                }
                let resolved = sqlx::query_as(
                    "UPDATE access_requests SET status = $1, resolved_by = $2, resolved_at = $3, resolution_note = $4
                     WHERE id = $5 AND status = 'pending' RETURNING *",
                )
                .bind(new_status)
                .bind(&caller.sub)
                .bind(&now_str)
                .bind(&note)
                .bind(&req_id)
                .fetch_optional(&mut *conn)
                .await?
                .ok_or_else(|| refused("Access request is no longer pending."))?;

                if new_status == "approved" {
                    sqlx::query(
                        "INSERT INTO grants (iss, sub, app_slug, role, effect, label, expires_at, created_at, created_by) \
                             VALUES ($1, $2, $3, $4, 'allow', $5, $6, $7, $8) \
                             ON CONFLICT (iss, sub, app_slug) DO UPDATE SET \
                               role = excluded.role, effect = 'allow', label = excluded.label, \
                               expires_at = excluded.expires_at, created_at = excluded.created_at, created_by = excluded.created_by",
                    )
                    .bind(&iss)
                    .bind(&sub)
                    .bind(&app_slug)
                    .bind(&requested_role)
                    .bind(&requester_label)
                    .bind(expires_at.as_deref())
                    .bind(&now_str)
                    .bind(&caller.sub)
                    .execute(&mut *conn)
                    .await?;
                }

                members::audit(
                    conn,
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
                .await?;

                events::emit(
                    conn,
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
                .await?;

                Ok(Json(resolved))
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
            .run(async |conn| {
                let bundles = load_all_bundles(conn).await?;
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
            .run(async |conn| {
                let slug = validate_slug(&params.slug)?;
                let name = params.name.trim().to_string();
                if name.is_empty() {
                    return Err(refused("Bundle name cannot be empty.").into());
                }
                let now = Utc::now().to_rfc3339();

                // Validate referenced apps exist.
                for mapping in &params.apps {
                    let Some(app) = load_app(conn, &mapping.app_slug).await? else {
                        return Err(refused(format!("App '{}' in bundle does not exist.", mapping.app_slug)).into());
                    };
                    if mapping.role.trim().is_empty() {
                        return Err(refused(format!("Role for app '{}' cannot be empty.", mapping.app_slug)).into());
                    }
                    if !app.roles.is_empty() && !app.roles.iter().any(|r| r == mapping.role.trim()) {
                        return Err(refused(format!("Role '{}' is not valid for '{}'. Allowed roles: {}.", mapping.role, app.slug, app.roles.join(", "))).into());
                    }
                }

                sqlx::query(
                    "INSERT INTO bundles (slug, name, description, updated_at) VALUES ($1, $2, $3, $4) \
                         ON CONFLICT (slug) DO UPDATE SET name = excluded.name, description = excluded.description, updated_at = excluded.updated_at",
                )
                .bind(&slug)
                .bind(&name)
                .bind(params.description.trim())
                .bind(&now)
                .execute(&mut *conn)
                .await?;

                sqlx::query("DELETE FROM bundle_apps WHERE bundle_slug = $1").bind(&slug).execute(&mut *conn).await?;

                for mapping in &params.apps {
                    sqlx::query("INSERT INTO bundle_apps (bundle_slug, app_slug, role) VALUES ($1, $2, $3)")
                        .bind(&slug)
                        .bind(&mapping.app_slug)
                        .bind(mapping.role.trim())
                        .execute(&mut *conn)
                        .await?;
                }

                members::audit(conn, &caller.sub, "bundle_upsert", json!({ "slug": slug, "app_count": params.apps.len() })).await?;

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
            .run(async |conn| {
                sqlx::query("DELETE FROM bundles WHERE slug = $1")
                    .bind(&params.slug)
                    .execute(&mut *conn)
                    .await?;
                members::audit(
                    conn,
                    &caller.sub,
                    "bundle_delete",
                    json!({ "slug": params.slug }),
                )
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
            .run(async |conn| {
                let iss = params.iss.as_deref().unwrap_or(&caller.iss).trim_end_matches('/').to_string();
                let sub = params.sub.trim().to_string();
                if sub.is_empty() {
                    return Err(refused("sub cannot be empty.").into());
                }
                let bundles = normalize_list(params.bundles);

                for b in &bundles {
                    if !bundle_exists(conn, b).await? {
                        return Err(refused(format!("Bundle '{b}' does not exist.")).into());
                    }
                }

                let now = Utc::now().to_rfc3339();
                let label = params.label.trim().to_string();

                sqlx::query("DELETE FROM user_bundles WHERE iss = $1 AND sub = $2")
                    .bind(&iss)
                    .bind(&sub)
                    .execute(&mut *conn)
                    .await?;

                for b in &bundles {
                    sqlx::query("INSERT INTO user_bundles (iss, sub, bundle_slug, label, created_at) VALUES ($1, $2, $3, $4, $5)")
                        .bind(&iss)
                        .bind(&sub)
                        .bind(b)
                        .bind(&label)
                        .bind(&now)
                        .execute(&mut *conn)
                        .await?;
                }

                members::audit(conn, &caller.sub, "user_bundles_set", json!({ "iss": iss, "sub": sub, "bundles": bundles })).await?;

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
            .run(async |conn| {
                let iss = params.iss.as_deref().unwrap_or(&caller.iss).trim_end_matches('/').to_string();
                let sub = params.sub.trim().to_string();
                if sub.is_empty() {
                    return Err(refused("sub cannot be empty.").into());
                }
                let effect = params.effect.unwrap_or_else(|| "allow".into());
                if !matches!(effect.as_str(), "allow" | "deny") {
                    return Err(refused("effect must be 'allow' or 'deny'.").into());
                }

                let Some(app) = load_app(conn, &params.app_slug).await? else {
                    return Err(refused(format!("App '{}' not found.", params.app_slug)).into());
                };

                let role = if effect == "deny" {
                    String::new()
                } else {
                    let r = params.role.trim().to_string();
                    if r.is_empty() {
                        return Err(refused("role is required when effect is 'allow'.").into());
                    }
                    if !app.roles.is_empty() && !app.roles.iter().any(|allowed| allowed == &r) {
                        return Err(refused(format!("Role '{}' is not valid for '{}'. Allowed roles: {}.", r, app.slug, app.roles.join(", "))).into());
                    }
                    r
                };

                let now = Utc::now();
                let now_str = now.to_rfc3339();
                let expires_at = params.expires_in_hours.map(|h| (now + Duration::hours(h.clamp(1, 24 * 365))).to_rfc3339());
                let label = params.label.trim().to_string();

                if app.owner_admin(&iss, &sub) {
                    return Err(refused("Owners have admin access. Transfer ownership first or suspend the member.").into());
                }
                sqlx::query(
                    "INSERT INTO grants (iss, sub, app_slug, role, effect, label, expires_at, created_at, created_by) \
                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) \
                         ON CONFLICT (iss, sub, app_slug) DO UPDATE SET \
                           role = excluded.role, effect = excluded.effect, label = excluded.label, \
                           expires_at = excluded.expires_at, created_at = excluded.created_at, created_by = excluded.created_by",
                )
                .bind(&iss)
                .bind(&sub)
                .bind(&app.slug)
                .bind(&role)
                .bind(&effect)
                .bind(&label)
                .bind(expires_at.as_deref())
                .bind(&now_str)
                .bind(&caller.sub)
                .execute(&mut *conn)
                .await?;
                members::audit(
                    conn,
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
            .run(async |conn| {
                let iss = params
                    .iss
                    .as_deref()
                    .unwrap_or(&caller.iss)
                    .trim_end_matches('/')
                    .to_string();

                sqlx::query("DELETE FROM grants WHERE iss = $1 AND sub = $2 AND app_slug = $3")
                    .bind(&iss)
                    .bind(&params.sub)
                    .bind(&params.app_slug)
                    .execute(&mut *conn)
                    .await?;
                members::audit(
                    conn,
                    &caller.sub,
                    "grant_revoke",
                    json!({ "iss": iss, "sub": params.sub, "app_slug": params.app_slug }),
                )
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
            .access(&parts, "members_list", AccessKind::Read)
            .await?;
        access.require(Role::Admin, "list members")?;
        access
            .run(async |conn| {
                let members = sqlx::query_as(
                    "SELECT iss, sub, role, label, created_at, suspended FROM members ORDER BY created_at, sub",
                )
                .fetch_all(&mut *conn)
                .await?;
                let invites = members::list_open_invites(conn).await?;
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
            .run(async |conn| {
                let Some(role) = Role::parse(&params.role) else {
                    return Err(refused("role must be 'editor' or 'admin'.").into());
                };
                let bundles = normalize_list(params.bundles);

                for b in &bundles {
                    if !bundle_exists(conn, b).await? {
                        return Err(refused(format!("Bundle '{b}' does not exist.")).into());
                    }
                }
                let ttl = params.ttl_hours.unwrap_or(24);

                let (invite, token) =
                    members::create_invite(conn, role, &params.label, ttl, &caller.sub).await?;
                for b in &bundles {
                    sqlx::query(
                        "INSERT INTO invite_bundles (invite_id, bundle_slug) VALUES ($1, $2)",
                    )
                    .bind(&invite.id)
                    .bind(b)
                    .execute(&mut *conn)
                    .await?;
                }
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
        let access = self
            .access(&parts, "invite_redeem", AccessKind::Write)
            .await?;
        let caller = access.caller;
        access
            .run(async |conn| {
                let token_hash = members::hash_token(params.token.trim());

                let invite_id: Option<String> = sqlx::query_scalar("SELECT id FROM invites WHERE token_hash = $1 AND redeemed_at IS NULL")
                    .bind(token_hash)
                    .fetch_optional(&mut *conn)
                    .await?;
                let Some(member) = members::redeem_invite(conn, caller, &params.token).await? else {
                    return Err(refused("Invite token is invalid, expired, or already used.").into());
                };

                let mut attached: Vec<String> = Vec::new();
                if let Some(id) = invite_id {
                    attached = sqlx::query_scalar("SELECT bundle_slug FROM invite_bundles WHERE invite_id = $1 ORDER BY bundle_slug")
                        .bind(&id)
                        .fetch_all(&mut *conn)
                        .await?;

                    let now = Utc::now().to_rfc3339();
                    for b in &attached {
                        sqlx::query(
                            "INSERT INTO user_bundles (iss, sub, bundle_slug, label, created_at) \
                             VALUES ($1, $2, $3, $4, $5) ON CONFLICT DO NOTHING",
                        )
                        .bind(&caller.iss)
                        .bind(&caller.sub)
                        .bind(b)
                        .bind(&member.label)
                        .bind(&now)
                        .execute(&mut *conn)
                        .await?;
                    }
                }

                Ok(Json(InviteRedeemed {
                    role: member.role.as_str().into(),
                    bundles: attached,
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
            .run(async |conn| {
                sqlx::query("DELETE FROM invite_bundles WHERE invite_id = $1")
                    .bind(&params.id)
                    .execute(&mut *conn)
                    .await?;
                let revoked = members::revoke_invite(conn, &params.id, &caller.sub).await?;
                if !revoked {
                    return Err(refused("Open invite not found.").into());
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
            .run(async |conn| {
                let iss = params.iss.as_deref().unwrap_or(&caller.iss).trim_end_matches('/');
                let sub = params.sub.trim();
                if iss == caller.iss && sub == caller.sub {
                    return Err(refused("You cannot suspend your own account.").into());
                }

                let changed = sqlx::query("UPDATE members SET suspended=$1 WHERE iss=$2 AND sub=$3")
                    .bind(params.suspended)
                    .bind(iss)
                    .bind(sub)
                    .execute(&mut *conn)
                    .await?
                    .rows_affected();
                if changed != 1 {
                    return Err(refused("Member not found.").into());
                }
                members::audit(
                    conn,
                    &caller.sub,
                    "member_suspend",
                    json!({
                        "actor_iss": caller.iss, "iss": iss, "sub": sub, "suspended": params.suspended
                    }),
                )
                .await?;
                Ok(Json(OkResult { ok: true }))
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
            .run(async |conn| {
                let iss = params
                    .iss
                    .as_deref()
                    .unwrap_or(&caller.iss)
                    .trim_end_matches('/')
                    .to_string();

                let slugs: Vec<String> = sqlx::query_scalar("SELECT slug FROM apps WHERE owner_iss = $1 AND owner_sub = $2 ORDER BY slug")
                    .bind(&iss).bind(&params.sub).fetch_all(&mut *conn).await?;
                if !slugs.is_empty() {
                    return Err(refused(format!("Transfer ownership first: {}. For immediate suspension use member_suspend.", slugs.join(", "))).into());
                }
                if caller.iss == iss && caller.sub == params.sub &&
                   !sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM members WHERE role='admin' AND NOT suspended AND NOT (iss=$1 AND sub=$2))")
                     .bind(&iss).bind(&params.sub).fetch_one(&mut *conn).await? {
                    return Err(refused("Cannot revoke the last Hub admin.").into());
                }
                let res = members::revoke_member(conn, &iss, &params.sub, &caller.sub)
                    .await?;
                if res == MemberUpdate::Updated {
                    sqlx::query("UPDATE access_requests SET status = 'denied', resolved_by = $3, resolved_at = $4, resolution_note = 'Membership revoked' WHERE iss = $1 AND sub = $2 AND status = 'pending'")
                        .bind(&iss)
                        .bind(&params.sub)
                        .bind(&caller.sub)
                        .bind(Utc::now().to_rfc3339())
                        .execute(&mut *conn).await?;
                    sqlx::query("DELETE FROM user_bundles WHERE iss = $1 AND sub = $2")
                        .bind(&iss)
                        .bind(&params.sub)
                        .execute(&mut *conn).await?;
                    sqlx::query("DELETE FROM grants WHERE iss = $1 AND sub = $2")
                        .bind(&iss)
                        .bind(&params.sub)
                        .execute(&mut *conn).await?;
                }
                match res {
                    MemberUpdate::Updated => Ok(Json(OkResult { ok: true })),
                    MemberUpdate::NotFound => Err(refused("Member not found.").into()),
                    MemberUpdate::LastAdmin => Err(refused("Cannot revoke the last Hub admin.").into()),
                }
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
        if caller.iss.is_empty() || caller.sub.is_empty() {
            return Err(refused("Missing caller identity."));
        }
        let mut tx = if access_kind == AccessKind::Read {
            self.db
                .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
                .await
                .map_err(internal)?
        } else {
            self.db.begin().await.map_err(internal)?
        };
        let mut call = ToolCall::new(SERVICE_NAME, tool_name, access_kind, caller, parts);
        let role = match membership(&mut tx, &caller.iss, &caller.sub)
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
        Ok(Access {
            caller,
            role,
            call,
            write: access_kind != AccessKind::Read,
            tx,
        })
    }
}

/// Keep catalog edits and their permission checks atomic across Hub replicas.
/// Token issuance, usage counters and health checks never take this lock.
pub async fn catalog_write(db: &Db) -> Result<Transaction<'static, Postgres>> {
    let mut tx = db.begin().await?;
    lock_catalog(&mut tx).await?;
    Ok(tx)
}

async fn lock_catalog(conn: &mut PgConnection) -> Result<()> {
    sqlx::query("SELECT pg_advisory_xact_lock('apps'::regclass::oid::bigint)")
        .execute(conn)
        .await?;
    Ok(())
}

async fn membership(conn: &mut PgConnection, iss: &str, sub: &str) -> Result<Option<(Role, bool)>> {
    let row: Option<(String, bool)> =
        sqlx::query_as("SELECT role, suspended FROM members WHERE iss=$1 AND sub=$2")
            .bind(iss)
            .bind(sub)
            .fetch_optional(conn)
            .await?;
    Ok(row.and_then(|(role, suspended)| Role::parse(&role).map(|r| (r, suspended))))
}

async fn check_resource(
    conn: &mut PgConnection,
    slug: &str,
    resource: &str,
) -> Result<(), ErrorData> {
    if !resource.is_empty()
        && sqlx::query("SELECT 1 FROM apps WHERE kind='mcp' AND status='live' AND mcp_resource=$1 AND slug<>$2 LIMIT 1")
            .bind(resource)
            .bind(slug)
            .fetch_optional(&mut *conn)
            .await
            .map_err(internal)?
            .is_some()
    {
        return Err(refused("Another live app already uses this MCP resource."));
    }
    Ok(())
}

async fn require_active_member(
    conn: &mut PgConnection,
    iss: &str,
    sub: &str,
) -> Result<(), ErrorData> {
    if iss.is_empty()
        || sub.is_empty()
        || !matches!(
            membership(conn, iss, sub).await.map_err(internal)?,
            Some((_, false))
        )
    {
        return Err(refused("Choose an active Hub member as owner."));
    }
    Ok(())
}

/// Resolves effective role for `(iss, sub)` on a target MCP resource URL (called by `mstack-auth`).
pub async fn effective_role_for_resource(
    conn: &mut PgConnection,
    iss: &str,
    sub: &str,
    resource: &str,
) -> Result<(Option<String>, Option<String>)> {
    let resource = resource.trim().trim_end_matches('/');
    let mut rows = resolved_roles(conn, iss, sub, None, Some(resource)).await?;
    Ok(match rows.pop() {
        Some((slug, role)) => (Some(slug), role),
        None => (None, None),
    })
}

/// Increments the aggregate, zero-PII usage counter and `last_used_at` timestamp for an app.
/// Called when `mstack-auth` successfully resolves an authorized role for the app's MCP resource.
pub async fn record_app_usage(conn: &mut PgConnection, app_slug: &str) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    sqlx::query("UPDATE apps SET usage_count = usage_count + 1, last_used_at = $1 WHERE slug = $2")
        .bind(&now)
        .bind(app_slug)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

/// Lists all active internal MCP resource URLs so `mstack-auth` can auto-register them.
pub async fn list_live_mcp_resources(conn: &mut PgConnection) -> Result<Vec<String>> {
    Ok(
        sqlx::query_scalar("SELECT mcp_resource FROM apps WHERE kind = 'mcp' AND mcp_resource != '' AND status = 'live' ORDER BY mcp_resource")
            .fetch_all(conn)
            .await?,
    )
}

/// Keep the catalog, individual app details and OAuth role lookup on the same rules.
pub async fn effective_role(
    conn: &mut PgConnection,
    iss: &str,
    sub: &str,
    app_slug: &str,
) -> Result<Option<String>> {
    Ok(resolved_roles(conn, iss, sub, Some(app_slug), None)
        .await?
        .pop()
        .and_then(|(_, role)| role))
}

async fn effective_roles_for_user(
    conn: &mut PgConnection,
    caller: &Caller,
) -> Result<HashMap<String, String>> {
    Ok(resolved_roles(conn, &caller.iss, &caller.sub, None, None)
        .await?
        .into_iter()
        .filter_map(|(slug, role)| Some((slug, role?)))
        .collect())
}

// One snapshot for OAuth: resource binding and authorization must never see different
// versions of the app. A live resource or a slug identifies at most one row.
async fn resolved_roles(
    conn: &mut PgConnection,
    iss: &str,
    sub: &str,
    slug: Option<&str>,
    resource: Option<&str>,
) -> Result<Vec<(String, Option<String>)>> {
    Ok(sqlx::query_as(
        "SELECT a.slug, CASE
            WHEN m.suspended OR g.effect = 'deny' THEN NULL
            WHEN m.sub IS NOT NULL AND a.kind <> 'external-mcp'
                 AND a.owner_iss = $1 AND a.owner_sub = $2 AND $1 <> '' AND $2 <> ''
                THEN 'admin'
            WHEN g.role <> '' THEN g.role
            ELSE (
                SELECT ba.role FROM user_bundles ub
                JOIN bundle_apps ba ON ba.bundle_slug = ub.bundle_slug
                WHERE ub.iss = $1 AND ub.sub = $2 AND ba.app_slug = a.slug
                ORDER BY array_position(a.roles, ba.role) DESC NULLS LAST, ba.role DESC LIMIT 1
            )
        END
        FROM apps a
        LEFT JOIN members m ON m.iss = $1 AND m.sub = $2
        LEFT JOIN grants g ON g.iss = $1 AND g.sub = $2 AND g.app_slug = a.slug
            AND (g.expires_at IS NULL OR g.expires_at::timestamptz > CURRENT_TIMESTAMP)
        WHERE ($3::text IS NULL OR a.slug = $3)
            AND ($4::text IS NULL OR (a.mcp_resource = $4 AND a.mcp_resource <> ''
                 AND a.kind = 'mcp' AND a.status = 'live'))",
    )
    .bind(iss.trim_end_matches('/'))
    .bind(sub)
    .bind(slug)
    .bind(resource)
    .fetch_all(conn)
    .await?)
}

async fn catalog_apps(
    conn: &mut PgConnection,
    caller: &Caller,
    is_admin: bool,
) -> Result<Vec<AppRecord>> {
    // Skip potentially large development briefs and Markdown until app_get.
    Ok(sqlx::query_as(
        "SELECT slug, name, tagline, kind, visibility, status, url, health_url, mcp_resource,
                repo_url, '' AS usage_md, roles, tags, owner_sub, owner_iss, review_since,
                health_status, health_checked_at, usage_count, last_used_at, created_at, updated_at
           FROM apps
          WHERE $1 OR visibility = 'public'
             OR (owner_iss = $2 AND owner_sub = $3 AND $2 <> '' AND $3 <> '')
          ORDER BY visibility DESC, name ASC",
    )
    .bind(is_admin)
    .bind(&caller.iss)
    .bind(&caller.sub)
    .fetch_all(conn)
    .await?)
}

async fn load_development(conn: &mut PgConnection, slug: &str) -> Result<Option<Development>> {
    let dev: Option<sqlx::types::Json<Development>> = sqlx::query_scalar(
        "SELECT development_json FROM apps WHERE slug = $1 AND development_json IS NOT NULL",
    )
    .bind(slug)
    .fetch_optional(conn)
    .await?;
    Ok(dev.map(|json| json.0))
}

async fn load_app(conn: &mut PgConnection, slug: &str) -> Result<Option<AppRecord>> {
    Ok(sqlx::query_as("SELECT * FROM apps WHERE slug = $1")
        .bind(slug)
        .fetch_optional(conn)
        .await?)
}

async fn load_all_bundles(conn: &mut PgConnection) -> Result<Vec<Bundle>> {
    Ok(sqlx::query_as(
        "SELECT b.*,
           COALESCE(jsonb_agg(jsonb_build_object('app_slug', ba.app_slug, 'role', ba.role)
               ORDER BY ba.app_slug) FILTER (WHERE ba.app_slug IS NOT NULL), '[]') AS apps
         FROM bundles b LEFT JOIN bundle_apps ba ON b.slug = ba.bundle_slug
         GROUP BY b.slug ORDER BY b.name",
    )
    .fetch_all(conn)
    .await?)
}

async fn bundle_exists(conn: &mut PgConnection, slug: &str) -> Result<bool> {
    Ok(
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM bundles WHERE slug = $1)")
            .bind(slug)
            .fetch_one(conn)
            .await?,
    )
}

fn infrastructure_bundle(bundles: &[String]) -> bool {
    bundles.iter().any(|b| b == "mstack-infrastructure")
}

async fn list_user_bundles(conn: &mut PgConnection, iss: &str, sub: &str) -> Result<Vec<String>> {
    let iss = iss.trim_end_matches('/');
    Ok(sqlx::query_scalar(
        "SELECT bundle_slug FROM user_bundles WHERE iss = $1 AND sub = $2 ORDER BY bundle_slug",
    )
    .bind(iss)
    .bind(sub)
    .fetch_all(conn)
    .await?)
}

async fn build_setup(
    conn: &mut PgConnection,
    caller: &Caller,
    hub_role: Option<Role>,
    apps: &[AppRecord],
    roles: &HashMap<String, String>,
) -> Result<MySetupResult> {
    let bundles = list_user_bundles(conn, &caller.iss, &caller.sub).await?;
    let mut accessible_apps = Vec::new();
    let mut requestable_apps = Vec::new();
    for app in apps {
        if app.status == "deprecated" || !app.visible_to(caller, false) {
            continue;
        }
        if let Some(role) = roles.get(&app.slug) {
            accessible_apps.push(SetupEntry {
                slug: app.slug.clone(),
                name: app.name.clone(),
                kind: app.kind.clone(),
                role: Some(role.clone()),
                url: app.url.clone(),
                install_commands: build_install_commands(app),
            });
        } else if app.visibility == "public" {
            requestable_apps.push(app.slug.clone());
        }
    }
    Ok(MySetupResult {
        iss: caller.iss.clone(),
        sub: caller.sub.clone(),
        hub_role: hub_role.map(|r| r.as_str().into()),
        can_create_infrastructure: hub_role == Some(Role::Admin) || infrastructure_bundle(&bundles),
        bundles,
        accessible_apps,
        requestable_apps,
    })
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
            "mcp" => "MCP Service (Rust, PostgreSQL)",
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
        out.push_str("Requested MCP services. Use each service’s own authorized connection. Never forward another service’s token or access its database directly.\n");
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
            "{step}. **MCP Service (`mstack` Rust + PostgreSQL):** Start from `https://github.com/markustripp/mstack` (`services/template`) with `axum`, `rmcp 3.11` (`skills-fs`), `sqlx` with a dedicated PostgreSQL role and schema using DATABASE_URL, multi-issuer JWKS auth (`src/kit/auth.rs`), zero-PII tool audit logging (`audit::begin`), centrally managed database backups, strict Clippy lints (`unwrap_used`/`expect_used`/`panic`/`todo = \"deny\"`), and `/health`. Enforce deny-by-default via `caller.role` (with local `members` fallback) and ship at least one `skills/<domain>/SKILL.md`.\n"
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

    #[tokio::test]
    async fn roles_bundles_overrides_expiry_and_resources() {
        let db = crate::kit::db::test_db(MIGRATIONS).await.unwrap();
        let mut acquired = db.acquire().await.unwrap();
        let conn = &mut *acquired;
        let now = Utc::now().to_rfc3339();

        // Seed two apps.
        sqlx::query("INSERT INTO apps (slug, name, tagline, kind, visibility, status, url, health_url, mcp_resource, repo_url, usage_md, roles, tags, owner_sub, created_at, updated_at) \
             VALUES ('headcode-www', 'Headcode WWW', 'Site CMS', 'mcp', 'public', 'live', 'https://headcodecms.com', 'https://api.headcodecms.com/health', 'https://api.headcodecms.com/mcp', '', '# Usage', '{viewer,editor,admin}', '{cms}', 'admin-1', $1, $1)")
                 .bind(&now)
                 .execute(&mut *conn).await
        .unwrap();
        sqlx::query(
            "INSERT INTO apps (slug, name, tagline, kind, visibility, status, url, health_url, mcp_resource, repo_url, usage_md, roles, tags, owner_sub, created_at, updated_at) \
             VALUES ('shopify', 'Shopify', 'Store', 'external-mcp', 'public', 'live', 'https://shopify.dev/mcp', '', '', '', '', '{external}', '{commerce}', 'admin-1', $1, $1)",
        )
        .bind(&now)
        .execute(&mut *conn)
        .await
        .unwrap();

        // Resource discovery returns only internal MCP apps.
        let resources = list_live_mcp_resources(conn).await.unwrap();
        assert_eq!(resources, vec!["https://api.headcodecms.com/mcp"]);

        // Create two bundles with different roles for headcode-www.
        sqlx::query("INSERT INTO bundles (slug, name, description, updated_at) VALUES ('marketing', 'Marketing', '', $1), ('leads', 'Leads', '', $1)")
            .bind(&now)
            .execute(&mut *conn)
            .await
            .unwrap();
        sqlx::query("INSERT INTO bundle_apps (bundle_slug, app_slug, role) VALUES ('marketing', 'headcode-www', 'viewer'), ('leads', 'headcode-www', 'editor'), ('marketing', 'shopify', 'external')").execute(&mut *conn).await
        .unwrap();

        let bundles = load_all_bundles(conn).await.unwrap();
        assert_eq!(bundles.len(), 2);
        assert_eq!(bundles[1].apps.len(), 2);
        let iss = "https://auth.headcodecms.com/api/auth";
        let sub = "user-anna";

        // Assign both bundles -> highest role (`editor`) wins over `viewer`.
        sqlx::query("INSERT INTO user_bundles (iss, sub, bundle_slug, label, created_at) VALUES ($1, $2, 'marketing', 'Anna', $3), ($1, $2, 'leads', 'Anna', $3)")
            .bind(iss)
            .bind(sub)
            .bind(&now)
            .execute(&mut *conn)
            .await
            .unwrap();

        let (app, role) =
            effective_role_for_resource(conn, iss, sub, "https://api.headcodecms.com/mcp")
                .await
                .unwrap();
        assert_eq!(app.as_deref(), Some("headcode-www"));
        assert_eq!(role.as_deref(), Some("editor"));

        // Zero-PII usage counter increments and sets last_used_at.
        record_app_usage(conn, "headcode-www").await.unwrap();
        record_app_usage(conn, "headcode-www").await.unwrap();
        let tracked = load_app(conn, "headcode-www").await.unwrap().unwrap();
        assert_eq!(tracked.usage_count, 2);
        assert!(tracked.last_used_at.is_some());

        // Explicit temporary allow grant (admin) overrides bundle.
        let future = (Utc::now() + Duration::hours(24)).to_rfc3339();
        sqlx::query(
            "INSERT INTO grants (iss, sub, app_slug, role, effect, label, expires_at, created_at, created_by) \
             VALUES ($1, $2, 'headcode-www', 'admin', 'allow', 'Anna', $3, $4, 'admin-1')",
        )
        .bind(iss)
        .bind(sub)
        .bind(&future)
        .bind(&now)
        .execute(&mut *conn)
        .await
        .unwrap();
        assert_eq!(
            effective_role(conn, iss, sub, "headcode-www")
                .await
                .unwrap()
                .as_deref(),
            Some("admin")
        );

        // Expired grant falls back to bundle role (`editor`).
        let past = (Utc::now() - Duration::hours(1)).to_rfc3339();
        sqlx::query("UPDATE grants SET expires_at = $1 WHERE iss = $2 AND sub = $3 AND app_slug = 'headcode-www'")
            .bind(&past)
            .bind(iss)
            .bind(sub)
            .execute(&mut *conn)
            .await
            .unwrap();
        assert_eq!(
            effective_role(conn, iss, sub, "headcode-www")
                .await
                .unwrap()
                .as_deref(),
            Some("editor")
        );

        // Explicit deny overrides bundles completely.
        sqlx::query("UPDATE grants SET effect = 'deny', expires_at = NULL WHERE iss = $1 AND sub = $2 AND app_slug = 'headcode-www'")
            .bind(iss)
            .bind(sub)
            .execute(&mut *conn)
            .await
            .unwrap();
        assert_eq!(
            effective_role(conn, iss, sub, "headcode-www")
                .await
                .unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn concurrent_decisions_have_one_winner_and_one_consistent_grant() -> Result<()> {
        let db = crate::kit::db::test_db(MIGRATIONS).await.unwrap();
        let mut acquired = db.acquire().await?;
        let conn = &mut *acquired;
        let hub = Hub {
            db,
            base_url: "local".into(),
            internal_secret: String::new(),
            skills: None,
        };
        members::upsert_member(conn, "issuer", "admin", Role::Admin, "", "test").await?;
        members::upsert_member(conn, "issuer", "user", Role::Editor, "", "test").await?;
        sqlx::query(
            "INSERT INTO apps (slug,name,kind,visibility,status,created_at,updated_at)
            VALUES ('app','Demo','mcp','public','live','now','now')",
        )
        .execute(&mut *conn)
        .await?;
        sqlx::query(
            "INSERT INTO access_requests (id,iss,sub,app_slug,requested_role,status,created_at)
            VALUES ('req','issuer','user','app','editor','pending','now')",
        )
        .execute(&mut *conn)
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
        let status: String =
            sqlx::query_scalar("SELECT status FROM access_requests WHERE id = 'req'")
                .fetch_one(&mut *conn)
                .await?;
        assert_eq!(
            status,
            if approve.is_ok() {
                "approved"
            } else {
                "denied"
            }
        );
        assert_eq!(
            effective_role(conn, "issuer", "user", "app")
                .await?
                .as_deref(),
            approve.is_ok().then_some("editor")
        );
        assert!(decide("approve").await.is_err());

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
