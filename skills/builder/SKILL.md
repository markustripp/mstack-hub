---
name: builder
description: Guide team members through creating a new internal MCP service, Next.js web app, or Claude Desktop app and registering it in the catalog.
---

# Building & Publishing Internal Apps

Every team member can draft new internal apps privately and request company-wide publication once ready.

## Workflow

1. **Generate a starter prompt + draft entry:**
   Call `create_app_prompt` with:
   - `kind`: `"mcp"` (Rust service on `markustripp/mstack`), `"webapp"` (Next.js 16 App Router), or `"claude-app"` (`@ui-sdk/web` installed via Claude Desktop "Install as app")
   - `name` and short `description`
   - `register_draft: true` (default) to reserve the slug as a `private` draft visible only to the creator and Hub admins.
2. **Iterate privately:**
   As the app comes online, update `url`, `health_url`, `mcp_resource`, `repo_url`, `usage_md`, and `roles` with `app_upsert` (keeping `visibility: "private"`).
   - Tip: Write clear `usage_md` with 3-5 concrete example prompts so teammates know how to use the app immediately.
   - Internal MCP services (`kind: "mcp"`) with a non-empty `mcp_resource` are automatically synced to `mstack-auth` via `/internal/resources`.
3. **Publish company-wide:**
   Ask a Hub admin to review the draft and call `app_publish` with `visibility: "public"` and `status: "live"`, then include the app in relevant role bundles via `bundle_upsert`.
