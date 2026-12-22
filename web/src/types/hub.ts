export type AppKind = "mcp" | "webapp" | "claude-app" | "external-mcp";

export type InstallCommands = {
  mcp_url: string;
  claude_code: string;
  codex: string;
  opencode: string;
  claude_desktop: string;
};

export type AppSummary = {
  slug: string;
  name: string;
  tagline: string;
  kind: AppKind;
  visibility: "private" | "public";
  status: "draft" | "live" | "deprecated";
  url: string;
  mcp_resource: string;
  roles: string[];
  tags: string[];
  owner_sub: string;
  owner_iss: string;
  review_since?: string | null;
  health_status: "up" | "down" | "unknown" | string;
  health_checked_at: string | null;
  usage_count?: number;
  last_used_at?: string | null;
  my_role: string | null;
  has_access: boolean;
};

export type AppRecord = AppSummary & {
  health_url: string;
  repo_url: string;
  usage_md: string;
  created_at: string;
  updated_at: string;
};

export type AppMode = 'business' | 'infrastructure'
export type Development = {
  mode: AppMode
  connected_mcps: string[]
  stage: 'draft' | 'in_review' | 'changes_requested' | 'merged' | 'deployment_failed' | 'deployed'
  pull_request: string | null
  deployed_revision: string | null
}

export type AppDetail = {
  development: Development | null
  app: AppRecord;
  install_commands: InstallCommands | null;
};

export type BundleAppMapping = {
  app_slug: string;
  role: string;
};

export type Bundle = {
  slug: string;
  name: string;
  description: string;
  apps: BundleAppMapping[];
  updated_at: string;
};

export type AccessRequest = {
  id: string;
  iss: string;
  sub: string;
  requester_label: string;
  app_slug: string;
  requested_role: string;
  reason: string;
  status: "pending" | "approved" | "denied";
  resolved_by: string | null;
  resolved_at: string | null;
  resolution_note: string;
  created_at: string;
};

export type SetupEntry = {
  slug: string;
  name: string;
  kind: AppKind;
  role: string | null;
  url: string;
  install_commands: InstallCommands | null;
};

export type MySetupResult = {
  iss: string;
  sub: string;
  hub_role: "editor" | "admin" | null;
  can_create_infrastructure: boolean;
  bundles: string[];
  accessible_apps: SetupEntry[];
  requestable_apps: string[];
};

export type Member = {
  suspended?: boolean;
  iss: string;
  sub: string;
  role: "editor" | "admin";
  label: string;
  created_at: string;
};

export type InviteInfo = {
  id: string;
  role: "editor" | "admin";
  label: string;
  expires_at: string;
  created_at: string;
};

export type MembersResult = {
  members: Member[];
  invites: InviteInfo[];
};

export type CreateAppPromptResult = {
  slug: string;
  prompt: string;
  registered_draft: boolean;
};

export type HubConfig = {
  org_name: string;
  logo_svg: string | null;
  logo_url: string | null;
  hero_eyebrow: string;
  hero_title: string;
  hero_subtitle: string;
  stale_days: number;
  theme?: "system" | "light" | "dark";
};
