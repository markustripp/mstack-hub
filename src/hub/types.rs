use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

use crate::kit::members::{InviteInfo, Role};

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, sqlx::FromRow)]
pub struct AppRecord {
    pub slug: String,
    pub name: String,
    pub tagline: String,
    /// `mcp` | `webapp` | `claude-app` | `external-mcp`
    pub kind: String,
    /// `private` (creator only) | `public` (company-wide)
    pub visibility: String,
    /// `draft` | `live` | `deprecated`
    pub status: String,
    pub url: String,
    pub health_url: String,
    pub mcp_resource: String,
    pub repo_url: String,
    pub usage_md: String,
    pub roles: Vec<String>,
    pub tags: Vec<String>,
    pub owner_sub: String,
    pub owner_iss: String,
    pub review_since: Option<String>,
    pub health_status: String,
    pub health_checked_at: Option<String>,
    pub usage_count: i64,
    pub last_used_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// Effective role of the current caller for this app (if any).
    #[sqlx(skip)]
    pub my_role: Option<String>,
    /// Whether the caller has an effective role.
    #[sqlx(skip)]
    pub has_access: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct AppSummary {
    pub slug: String,
    pub name: String,
    pub tagline: String,
    pub kind: String,
    pub visibility: String,
    pub status: String,
    pub url: String,
    pub mcp_resource: String,
    pub roles: Vec<String>,
    pub tags: Vec<String>,
    pub owner_sub: String,
    pub owner_iss: String,
    pub review_since: Option<String>,
    pub health_status: String,
    pub health_checked_at: Option<String>,
    pub usage_count: i64,
    pub last_used_at: Option<String>,
    pub my_role: Option<String>,
    pub has_access: bool,
}

#[derive(Serialize, JsonSchema)]
pub struct AppsList {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub setup: Option<MySetupResult>,
    pub apps: Vec<AppSummary>,
}

#[derive(Serialize, JsonSchema)]
pub struct AppDetail {
    pub app: AppRecord,
    /// Visible only to the owner and Hub admins.
    pub development: Option<Development>,
    pub install_commands: Option<InstallCommands>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct InstallCommands {
    pub mcp_url: String,
    pub claude_code: String,
    pub codex: String,
    pub opencode: String,
    pub claude_desktop: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct AppsListParams {
    /// Also return the complete personal setup from the same catalog snapshot.
    #[serde(default)]
    pub include_setup: bool,
    /// Optional filter: `private` or `public`.
    pub visibility: Option<String>,
    /// Optional filter: `mcp`, `webapp`, `claude-app`, or `external-mcp`.
    pub kind: Option<String>,
    /// Optional tag filter (exact match, case-insensitive).
    pub tag: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct SlugParams {
    pub slug: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct AppUpsertParams {
    /// Lowercase URL-safe slug (e.g. `headcode-www`, `pim`, `shopify`).
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub tagline: String,
    /// `mcp` | `webapp` | `claude-app` | `external-mcp`
    pub kind: String,
    /// `private` (default for non-admins) or `public` (admins only).
    pub visibility: Option<String>,
    /// `draft` | `live` | `deprecated`
    pub status: Option<String>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub health_url: String,
    /// OAuth 2.1 RFC 8707 resource URL (e.g. `https://api.headcodecms.com/mcp`) for internal mstack MCP services.
    #[serde(default)]
    pub mcp_resource: String,
    #[serde(default)]
    pub repo_url: String,
    /// Markdown usage guide shown on the app detail page.
    #[serde(default)]
    pub usage_md: String,
    /// Ordered roles from lowest to highest privilege (e.g. `["viewer", "editor", "admin"]`).
    #[serde(default)]
    pub roles: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct TransferOwnershipParams {
    pub slug: String,
    /// Target member's issuer. Defaults to the caller's issuer.
    pub iss: Option<String>,
    /// Target member's verified subject from my_setup or members_list.
    pub sub: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct MemberSuspensionParams {
    pub iss: Option<String>,
    pub sub: String,
    /// Set to false to restore access.
    pub suspended: bool,
}

#[derive(Deserialize, JsonSchema)]
pub struct AppPublishParams {
    pub slug: String,
    /// `private` or `public`
    pub visibility: String,
    /// Optional lifecycle status: `draft`, `live`, or `deprecated`.
    pub status: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct BundleAppMapping {
    pub app_slug: String,
    /// Role granted for internal apps (e.g. `editor`, `admin`), or `external` for external SaaS MCPs.
    pub role: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, sqlx::FromRow)]
pub struct Bundle {
    pub slug: String,
    pub name: String,
    pub description: String,
    #[sqlx(json)]
    pub apps: Vec<BundleAppMapping>,
    pub updated_at: String,
}

#[derive(Serialize, JsonSchema)]
pub struct BundlesList {
    pub bundles: Vec<Bundle>,
}

#[derive(Deserialize, JsonSchema)]
pub struct BundleUpsertParams {
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub apps: Vec<BundleAppMapping>,
}

#[derive(Deserialize, JsonSchema)]
pub struct UserBundlesSetParams {
    /// Issuer URL (defaults to caller's own issuer if omitted).
    pub iss: Option<String>,
    /// User `sub` identifier.
    pub sub: String,
    /// Optional human-readable non-PII label (e.g. `Anna · Marketing`).
    #[serde(default)]
    pub label: String,
    /// Full list of bundle slugs assigned to this user.
    pub bundles: Vec<String>,
}

#[derive(Serialize, JsonSchema)]
pub struct UserBundlesResult {
    pub iss: String,
    pub sub: String,
    pub bundles: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct GrantSetParams {
    /// Issuer URL (defaults to caller's own issuer if omitted).
    pub iss: Option<String>,
    pub sub: String,
    pub app_slug: String,
    /// Role defined by the target app (e.g. `editor`, `admin`). Ignored when `effect == "deny"`.
    #[serde(default)]
    pub role: String,
    /// `allow` (default) or `deny` (explicitly revokes even if granted by a bundle).
    pub effect: Option<String>,
    #[serde(default)]
    pub label: String,
    /// Optional temporary grant TTL in hours (e.g. `48` for 48-hour launch access).
    pub expires_in_hours: Option<i64>,
}

#[derive(Serialize, JsonSchema)]
pub struct GrantResult {
    pub iss: String,
    pub sub: String,
    pub app_slug: String,
    pub role: String,
    pub effect: String,
    pub expires_at: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct GrantRevokeParams {
    pub iss: Option<String>,
    pub sub: String,
    pub app_slug: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct AccessRequestCreateParams {
    pub app_slug: String,
    pub requested_role: String,
    #[serde(default)]
    pub reason: String,
    #[serde(default)]
    pub requester_label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, sqlx::FromRow)]
pub struct AccessRequest {
    pub id: String,
    pub iss: String,
    pub sub: String,
    pub requester_label: String,
    pub app_slug: String,
    pub requested_role: String,
    pub reason: String,
    pub status: String,
    pub resolved_by: Option<String>,
    pub resolved_at: Option<String>,
    pub resolution_note: String,
    pub created_at: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct AccessRequestsListParams {
    /// Optional filter: `pending`, `approved`, or `denied`.
    pub status: Option<String>,
}

#[derive(Serialize, JsonSchema)]
pub struct AccessRequestsList {
    pub requests: Vec<AccessRequest>,
}

#[derive(Deserialize, JsonSchema)]
pub struct AccessRequestResolveParams {
    pub request_id: String,
    /// `approve` or `deny`
    pub decision: String,
    #[serde(default)]
    pub note: String,
    /// Optional override TTL in hours when approving.
    pub expires_in_hours: Option<i64>,
}

#[derive(Serialize, JsonSchema)]
pub struct SetupEntry {
    pub slug: String,
    pub name: String,
    pub kind: String,
    pub role: Option<String>,
    pub url: String,
    pub install_commands: Option<InstallCommands>,
}

#[derive(Serialize, JsonSchema)]
pub struct MySetupResult {
    pub iss: String,
    pub sub: String,
    pub hub_role: Option<String>,
    pub can_create_infrastructure: bool,
    pub bundles: Vec<String>,
    pub accessible_apps: Vec<SetupEntry>,
    pub requestable_apps: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AppMode {
    Business,
    Infrastructure,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Draft,
    InReview,
    ChangesRequested,
    Merged,
    DeploymentFailed,
    Deployed,
}

#[derive(Serialize, Deserialize, JsonSchema)]
pub struct Development {
    pub mode: AppMode,
    pub connected_mcps: Vec<String>,
    pub stage: Stage,
    pub pull_request: Option<String>,
    /// Last successfully deployed version, including during later reviews.
    pub deployed_revision: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct DevelopmentUpdate {
    pub slug: String,
    /// Owners submit in_review. Only Hub admins can report other outcomes.
    pub stage: Stage,
    /// Exact HTTPS pull request URL without credentials or query parameters.
    pub pull_request: String,
    /// Required for deployed. Full Git commit hash.
    pub revision: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct CreateAppPromptParams {
    /// business starts with a local mock UI. infrastructure builds the service immediately.
    /// Infrastructure requires a Hub admin or the mstack-infrastructure bundle.
    pub mode: Option<AppMode>,
    /// Primary catalog kind (`mcp` | `webapp`). Optional when `components` is provided.
    #[serde(default)]
    pub kind: Option<String>,
    /// Legacy clients without a mode can combine mcp, internal-app and website. MCP always includes internal-app.
    #[serde(default)]
    pub components: Vec<String>,
    pub name: String,
    pub description: String,
    /// Optional slugs of existing catalog MCP services that the new app should call via `/mcp`.
    #[serde(default)]
    pub connected_mcps: Vec<String>,
    /// If true (default), pre-registers a private draft app in the catalog right away.
    #[serde(default = "default_true")]
    pub register_draft: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Serialize, JsonSchema)]
pub struct CreateAppPromptResult {
    pub kind: String,
    pub components: Vec<String>,
    pub slug: String,
    pub registered_draft: bool,
    pub prompt: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct InviteCreateParams {
    /// Hub role: `editor` (regular company member) or `admin` (hub administrator).
    pub role: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub ttl_hours: Option<i64>,
    /// Optional bundle slugs granted automatically when this invite is redeemed (e.g. `["marketing"]`).
    #[serde(default)]
    pub bundles: Vec<String>,
}

#[derive(Serialize, JsonSchema)]
pub struct InviteCreated {
    pub invite: InviteInfo,
    pub bundles: Vec<String>,
    pub token: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct InviteRedeemParams {
    pub token: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct InviteRevokeParams {
    pub id: String,
}

#[derive(Serialize, JsonSchema)]
pub struct InviteRedeemed {
    pub role: String,
    pub bundles: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct MemberRevokeParams {
    pub iss: Option<String>,
    pub sub: String,
}

#[derive(Serialize, JsonSchema, sqlx::FromRow)]
pub struct HubMember {
    pub iss: String,
    pub sub: String,
    #[schemars(with = "Role")]
    pub role: String,
    pub label: String,
    pub created_at: String,
    pub suspended: bool,
}

#[derive(Serialize, JsonSchema)]
pub struct MembersResult {
    pub members: Vec<HubMember>,
    pub invites: Vec<InviteInfo>,
}

#[derive(Serialize, JsonSchema)]
pub struct OkResult {
    pub ok: bool,
}
