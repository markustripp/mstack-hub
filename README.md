# mstack Hub

Give teams one place to find the services they can use in a web app, a conversation or an automated workflow. A person and their AI assistant can both find the image rights service and check whether a photo is licensed for print. The service decides what the caller can see.

[![AI Architecture. People and triggers use apps, AI assistants and workflows to call internal and external MCP services.](docs/ai-architecture.svg)](docs/ai-architecture.svg)

## How the Hub works

An internal app catalog for people and AI agents. Members find services, request access and get connection instructions.

[![Auth and Hub use separate databases in one PostgreSQL 19 instance. The apps database holds a schema per service.](docs/mstack-hub.svg)](docs/mstack-hub.svg)

[All architecture diagrams](https://mstack.mext.at/#architecture) · [Download the Excalidraw source](https://mstack.mext.at/diagrams/ai-architecture.excalidraw)

## Design

- **Hub** manages ownership, approvals and role bundles. One Rust service hosts the MCP tools, skills and Vite UI. PostgreSQL 19 stores the catalog in its own database.
- **[Auth](https://github.com/markustripp/mstack/tree/main/services/auth)** handles sign-in and issues tokens for each resource. Each service enforces access.
- **Clients** search connected tools and call services directly. The Hub stays out of the request path for tool calls.

## Catalog and access

- Register internal MCP services, apps, websites and external MCP connectors. The creation form generates a starter prompt. `create_app_prompt` also supports websites. Selecting a service for a prompt grants no permissions.
- Members see published company apps. They can request access with `access_request_create` and get connection instructions with `my_setup`.
- Review the MCP and health URLs before activating an app. The Hub checks up to eight live HTTPS endpoints at a time every minute, with a three-second timeout and no redirects. Leave the health URL empty to skip checks. Changes to live endpoints require admin approval.
- Assign bundles to members or one-time invites. Individual grants can allow or deny access and expire after a specified number of hours.
- Auth can read live internal resources from `/internal/resources` and query `/internal/role` when issuing a token. Clients call each service directly. A Hub admin manages the catalog. App roles, external permissions and separate memberships such as Headcode CMS still apply.

## From idea to review

**Create an App** on the home page opens one form. Each new app starts as a private draft. Copy the prompt into Claude Code or Codex with the mstack checkout available. The prototype uses synthetic data.

Turn on **Infrastructure App** to start a Rust MCP service directly. Every app includes a web interface, even if it only explains how to connect to Claude. Hub admins have access by default. To enable it for an editor, create the reserved `mstack-infrastructure` bundle once with `bundle_upsert` and an empty `apps` list. Assign it using `user_bundles_set` or an invitation. Preserve existing assignments when replacing a user's bundles. Remove the bundle from the user to revoke access. This controls service prompts only. It grants no deployment rights or access to service data.

For drafts created with an explicit `mode`, the owner and Hub admins can see planned services, review status and the last deployed commit in App Details. The owner submits a pull request link. A Hub admin records review and deployment outcomes in the UI or through [app_development_update](skills/builder/SKILL.md). Verify checks in the linked pull request. The Hub does not poll Git or execute deployments.

A new review leaves the current version and access unchanged. Activation and company-wide publication are separate admin decisions. Existing catalog entries are unchanged. Legacy MCP prompts without a mode fall back to a prototype for members without infrastructure access.

## Run locally

Use adjacent checkouts of `mstack` and `mstack-hub`, plus a local PostgreSQL 19 container in Docker with separate databases for Auth and Hub. From the Hub root, start Auth in one terminal with Node.js 26 (`pg`) and its `DATABASE_URL`. Without a mail provider, the local sign-in link appears in the Auth log. Keep it private.

Set `AUTH_MIGRATION_URL`, `AUTH_DATABASE_URL`, `HUB_MIGRATION_URL` and `HUB_DATABASE_URL` in the corresponding terminals. Run migrations with the deployment login before startup (`node server.mjs --migrate` for Auth and `cargo run -- --migrate` for Rust). Switch to the runtime login for normal use. In a disposable local database only, `MSTACK_ALLOW_DDL=1` permits running with a schema owner after migration.

```bash
cd ../mstack/services/auth
npm ci
(cd web && npm ci && npm run build)
DATABASE_URL="$AUTH_MIGRATION_URL" node server.mjs --migrate
DATABASE_URL="$AUTH_DATABASE_URL" BETTER_AUTH_SECRET="$(openssl rand -hex 32)" MCP_RESOURCES=http://localhost:3080/mcp node server.mjs
```

In a second terminal at the Hub root, set `DATABASE_URL` to the Hub database, build the UI and start the Hub. Optionally run `DATABASE_URL="$HUB_DATABASE_URL" cargo run -- seed seed.example.json` after migration and before the first start.

```bash
(cd web && npm ci && npm run build)
DATABASE_URL="$HUB_MIGRATION_URL" cargo run -- --migrate
DATABASE_URL="$HUB_DATABASE_URL" cargo run -- serve
```

Open [localhost:3080](http://localhost:3080) and sign in. On first startup without an admin, the Hub writes a one-time invitation to `data/bootstrap-invite.txt`. Redeem it within 24 hours. Run `node scripts/smoke.mjs http://localhost:3080/mcp` in another terminal to check the public endpoints.

This setup tests the Hub itself. To issue roles for other services, set a shared `MSTACK_HUB_SECRET` on both processes and set `MSTACK_HUB_URL=http://localhost:3080` on Auth. Register each service with its exact MCP resource URL.

## CLI

CLI commands connect to PostgreSQL via `DATABASE_URL`. With a restricted runtime role, run `mstack-hub --migrate` using the deployment role before starting a new release.

```text
mstack-hub [serve | --migrate
            | invite create <editor|admin> [label]
            | member add <iss> <sub> <editor|admin> [label]
            | bundle assign <iss> <sub> <bundle-slug> [label]
            | seed <seed.json>]
```

## App ownership

The creator owns the internal app. Once the service is live, the active owner receives its `admin` role. Removing a bundle or publishing the app keeps ownership intact. The Hub checks the issuer and subject together. External providers and services with separate membership lists still enforce their own access rules.

1. Save a private draft. A Hub admin verifies the MCP endpoint and activates it privately or publishes it. Only live internal MCP resources receive roles from the Hub.
2. In the app details, choose **Transfer ownership**. Choose an active member. Use the new owner’s ID and issuer from the Account menu. The current owner or a Hub admin can also call `app_transfer_ownership` with `slug`, `iss` and `sub`. The transfer is audited. Independent grants and bundles stay in place.
3. Before calling `member_revoke`, transfer all their apps, including drafts and archived entries. For an urgent suspension, choose **Approvals & Access → Suspend** or call `member_suspend` with `suspended: true`. Set it to `false` to restore access. You cannot suspend yourself or the last active Hub admin. The Hub blocks that member’s requests and stops supplying roles for new tokens. Previously issued tokens can remain valid until expiry. Disable the account at its identity provider and revoke independent service memberships separately.

## Owner migration and activity

Before upgrading, back up PostgreSQL with `mstack/infra/postgres/backup.sh`. Existing apps without a verified owner issuer stay under admin control. New apps record both identifiers. Check existing private live endpoints before upgrading. An existing explicit denial stays in force until a Hub admin removes it.

Activity counts successful role lookups during token issuance. It does not measure tool calls. The review period starts at publication (existing live apps use their previous update date). Keep active restarts the period without recording usage. Only admins can archive an app. There is no automatic archive or deletion.

## Configuration

[Compose](compose.yaml) takes `MSTACK_HUB_DOMAIN` for HTTPS routing, `MSTACK_HUB_URL` for the public origin and `AUTH_ISSUERS` for trusted issuers. It passes the public origin to Rust as `MSTACK_URL`. On Auth, `MSTACK_HUB_URL` must be reachable from the Auth process.
- `MSTACK_HUB_CONFIG_FILE` points to public UI configuration. Compose mounts `MSTACK_HUB_CONFIG_DIR` (default `./config`) read-only at `/config` and reads `/config/hub-config.json`. Keep secrets out of this directory.
- `MSTACK_URL` · Public base URL (e.g. `https://hub.example.com`)
- `AUTH_ISSUERS` · Comma-separated trusted OAuth 2.1 issuer URLs
- `MSTACK_HUB_SECRET` · Shared secret for `mstack-auth` calls to `/internal/role` and `/internal/resources`
- `DATABASE_URL` · PostgreSQL 19 connection URL for the Hub database (use a restricted runtime role and run `--migrate` with the deployment role first)
- `MSTACK_DB_POOL_SIZE` · Optional PostgreSQL connection pool size (default `2`)
- `MSTACK_DATA_DIR` · Data directory for runtime files such as `bootstrap-invite.txt` (default `./data`)
- `MSTACK_SKILLS_DIR` · Directory containing MCP skills (default `./skills`)
- `MSTACK_WEB_DIR` · Built Vite SPA directory served at `/` (default `./web/dist`, `/app/web` in Docker)
- `MSTACK_HUB_WEB_CLIENT_ID` · Optional pre-registered OAuth 2.1 public `client_id` for the web UI (auto-registers via DCR if omitted)
- `MSTACK_HUB_ORG_NAME` · Display name shown in the web UI and OAuth metadata (default `mstack Hub`)
- `MSTACK_HUB_THEME_CSS` · Optional path to a mounted CSS file served at `/theme.css` to override `shadcn/ui` tokens (e.g. corporate brand theme) without forking
- `MSTACK_EVENT_URL` / `MSTACK_EVENT_SECRET` · Optional HMAC-SHA256 webhook receiver for outbox events

## Ecosystem

- **[mstack.mext.at](https://mstack.mext.at)** · Architecture overview, diagrams, and product walkthrough
- **[`markustripp/mstack`](https://github.com/markustripp/mstack)** · Core Rust MCP backend stack (`rmcp`, PostgreSQL, Better Auth, Uncloud)
- **[Headcode CMS](https://headcodecms.com)** ([`headcodecms/headcodecms`](https://github.com/headcodecms/headcodecms)) · Single-tenant agentic web CMS built on `mstack`
- **[mext.at](https://mext.at)** · Articles and notes by Markus Tripp

## License

MIT
