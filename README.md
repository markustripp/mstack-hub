# mstack Hub

Single-tenant internal MCP App Store — app catalog, role bundles, zero-PII onboarding, and access requests for organizations running on [`markustripp/mstack`](https://github.com/markustripp/mstack).

> Architecture overview & screenshots: **[mstack.mext.at](https://mstack.mext.at)** · Core Rust MCP stack: **[`mstack`](https://github.com/markustripp/mstack)** · Flagship CMS: **[Headcode CMS](https://headcodecms.com)**

Built in Rust (`axum`, `rmcp 3.11` with `skills-fs`, native embedded `turso 0.9`, multi-issuer JWKS `sub`-only auth, zero-PII `mstack::audit` tool logs, embedded Vite + Tailwind v4 + `shadcn/ui` `--base ui-sdk` SPA served directly from the same ~6 MiB container — no separate Vercel or Node server required).

## What it does (v0.2)

- **App Catalog (`private` -> `public`):** Register internal **MCP Services** (`Rust, Turso`), **Internal Apps** (`Vite, shadcn/ui`), **Websites / E-Commerce** (`Next.js, SEO`), and **External MCP** SaaS connectors with `usage_md`, app-defined `roles`, tags, and passive 60s `/health` checks.
- **Guided App Creation:** Multi-select **MCP Service**, **Internal App**, and/or **Website / E-Commerce** to generate a guardrailed starter prompt aligned to the `mstack` architecture and reserve a `private` draft right away.
- **Role Bundles & Overrides:** Group apps + roles into bundles (e.g. `marketing`, `engineering`), assign bundles to users or one-time invites, and apply per-user `allow`/`deny` overrides with optional `expires_in_hours` (just-in-time access).
- **Zero-PII Onboarding & Access Requests:** Identify callers strictly by `(iss, sub)`. Onboard teammates with hashed one-time invite tokens (`invite_create` / `invite_redeem`). Team members see all `public` company apps, copy ready-to-run MCP commands via `my_setup`, and request missing access via `access_request_create`.
- **Optional `mstack-auth` Bridge:** Exposes secret-guarded `/internal/role` and `/internal/resources` so `mstack-auth` can auto-discover internal MCP resources and embed the user's effective `role` into RFC 9068 access tokens. Standalone `mstack` services stay 100% standalone-compatible.

## Quick start (local)

```bash
cargo run -- serve
# or seed sample apps & bundles first:
cargo run -- seed seed.example.json
node scripts/smoke.mjs http://127.0.0.1:3080/mcp
```

## CLI

```text
mstack-hub [serve | migrate
            | invite create <editor|admin> [label]
            | member add <iss> <sub> <editor|admin> [label]
            | bundle assign <iss> <sub> <bundle-slug> [label]
            | seed <seed.json>
            | backup <dest.db>]
```

## Environment variables

- `MSTACK_URL` — Public base URL (e.g. `https://hub.example.com`)
- `AUTH_ISSUERS` — Comma-separated trusted OAuth 2.1 issuer URLs
- `MSTACK_HUB_SECRET` — Shared secret for `mstack-auth` calls to `/internal/role` and `/internal/resources`
- `MSTACK_DATA_DIR` — Data directory for `hub.db` and `backups/` (default `./data`)
- `MSTACK_SKILLS_DIR` — Directory containing MCP skills (default `./skills`)
- `MSTACK_WEB_DIR` — Built Vite SPA directory served at `/` (default `./web/dist`, `/app/web` in Docker)
- `MSTACK_HUB_WEB_CLIENT_ID` — Optional pre-registered OAuth 2.1 public `client_id` for the web UI (auto-registers via DCR if omitted)
- `MSTACK_HUB_ORG_NAME` — Display name shown in the web UI and OAuth metadata (default `mstack Hub`)
- `MSTACK_HUB_THEME_CSS` — Optional path to a mounted CSS file served at `/theme.css` to override `shadcn/ui` tokens (e.g. corporate brand theme) without forking
- `MSTACK_EVENT_URL` / `MSTACK_EVENT_SECRET` — Optional HMAC-SHA256 webhook receiver for outbox events

## Ecosystem

- **[mstack.mext.at](https://mstack.mext.at)** — Architecture overview, diagrams, and product walkthrough
- **[`markustripp/mstack`](https://github.com/markustripp/mstack)** — Core Rust MCP backend stack (`rmcp`, Turso, Better Auth, Uncloud)
- **[Headcode CMS](https://headcodecms.com)** ([`headcodecms/headcodecms`](https://github.com/headcodecms/headcodecms)) — Single-tenant agentic web CMS built on `mstack`
- **[mext.at](https://mext.at)** — Articles and notes by Markus Tripp

## License

MIT
