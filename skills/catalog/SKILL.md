---
name: catalog
description: Discover company apps, read usage guides, copy MCP setup commands, and onboard new team members.
---

# App Catalog & Onboarding

Use this skill whenever a user asks which internal apps exist, how to connect them, or how to get started.

## Workflows

### 1. First-time sign-in
- If tools return an access refusal, ask the user for their one-time invite token and call `invite_redeem`.
- Immediately follow up with `my_setup` to show their assigned bundles, accessible apps, and ready-to-copy setup commands.

### 2. Browsing apps
- Call `apps_list` (optional filters: `kind`, `visibility`, `tag`) to see all `public` company apps plus the user's own `private` drafts.
- Each app shows `health_status` (`up`, `down`, `unknown`), `my_role`, and `has_access`.
- Call `app_get` for the app's `usage_md` guide, available `roles`, and MCP `install_commands` (Claude Code, Codex, OpenCode, Claude Desktop).

### 3. Requesting missing access
- If a user sees a `public` app where `has_access` is `false` (or wants a higher role), check its `roles` via `app_get` and call `access_request_create` with a short `reason`.
- External SaaS MCPs (`kind: "external-mcp"`, e.g. Shopify or HubSpot) authenticate directly via the vendor's OAuth flow — show the user the `install_commands` from `app_get`.
