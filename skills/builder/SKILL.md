---
name: builder
description: Guide team members through creating a new MCP Service (Rust, Turso), Internal App (Vite, shadcn/ui), and/or Website / E-Commerce (Next.js, SEO) and registering it in the catalog.
---

# Building & Publishing Apps

Every team member can draft new apps privately and request company-wide publication once ready.

## Workflow

1. **Clarify access defaults first:**
   Before generating a new app, ask the owner briefly:
   - The creator gets app admin rights. Who else should have access?
   - Which roles should it define (`viewer`, `editor`, `admin`), and are any routes public or restricted at the network layer (company IP / VPN)?
2. **Generate a starter prompt + draft entry:**
   Call `create_app_prompt` with:
   - `components`: any combination of `"mcp"` (**MCP Service** — Rust, Turso on `markustripp/mstack`), `"internal-app"` (**Internal App** — embedded Vite + `shadcn/ui` SPA via `src/kit/spa.rs`), and `"website"` (**Website / E-Commerce** — Next.js + SEO)
   - `name` and short `description`
   - `register_draft: true` (default) to reserve the slug as a `private` draft visible only to the creator and Hub admins.
3. **Iterate privately:**
   As the app comes online, update `url`, `health_url`, `mcp_resource`, `repo_url`, `usage_md`, and `roles` with `app_upsert` (keeping `visibility: "private"`).
   - Tip: Document in `usage_md` both 3-5 concrete example prompts **and** the app's auth model (which actions require a Hub role vs. any signed-in user vs. network restriction).
   - Internal MCP services (`kind: "mcp"`) with a non-empty `mcp_resource` are automatically synced to `mstack-auth` via `/internal/resources`.
4. **Publish to the organization:**
   A Hub admin verifies the MCP endpoint, the optional HTTPS health URL and the roles. Use `app_publish` with `status` set to `live` and `visibility` set to `private` for the owner, or `public` for the organization. Add team access through `bundle_upsert`.
