# mstack Hub

An internal app catalog for people and AI agents. Members find services, request access and get connection instructions.

## Design

- **Hub** manages ownership, approvals and role bundles. One Rust service hosts the MCP tools, skills and Vite UI. Turso stores the catalog.
- **[Auth](https://github.com/markustripp/mstack/tree/main/services/auth)** handles sign-in and issues tokens for each resource. Each service enforces access.
- **Clients** search connected tools and call services directly. The Hub stays out of the request path for tool calls.

## Catalog and access

- Register internal MCP services, apps, websites and external MCP connectors. The creation form generates a starter prompt. `create_app_prompt` also supports websites. Selecting a service for a prompt grants no permissions.
- Members see published company apps. They can request access with `access_request_create` and get connection instructions with `my_setup`.
- Review the MCP and health URLs before activating an app. The Hub checks up to eight live HTTPS endpoints at a time every minute, with a three-second timeout and no redirects. Leave the health URL empty to skip checks. Changes to live endpoints require admin approval.
- Assign bundles to members or one-time invites. Individual grants can allow or deny access and expire after a specified number of hours.
- Auth can read live internal resources from `/internal/resources` and query `/internal/role` when issuing a token. Clients call each service directly. A Hub admin manages the catalog. App roles, external permissions and separate memberships such as Headcode CMS still apply.

## Run locally

Use adjacent checkouts of `mstack` and `mstack-hub`. From the Hub root, start Auth in one terminal with Node.js 26. Without a mail provider, the local sign-in link appears in the Auth log. Keep it private.

```bash
cd ../mstack/services/auth
npm ci
(cd web && npm ci && npm run build)
BETTER_AUTH_SECRET="$(openssl rand -hex 32)" MCP_RESOURCES=http://localhost:3080/mcp node server.mjs
```

In a second terminal at the Hub root, build the UI and start the Hub. Optionally run `cargo run -- seed seed.example.json` before the first start.

```bash
(cd web && npm ci && npm run build)
cargo run -- serve
```

Open [localhost:3080](http://localhost:3080) and sign in. On first startup without an admin, the Hub writes a one-time invitation to `data/bootstrap-invite.txt`. Redeem it within 24 hours. Run `node scripts/smoke.mjs http://localhost:3080/mcp` in another terminal to check the public endpoints.

This setup tests the Hub itself. To issue roles for other services, set a shared `MSTACK_HUB_SECRET` on both processes and set `MSTACK_HUB_URL=http://localhost:3080` on Auth. Register each service with its exact MCP resource URL.

## CLI

Stop the service before running a command that opens the same data directory. Use the same `MSTACK_DATA_DIR` as the service.

```text
mstack-hub [serve | migrate
            | invite create <editor|admin> [label]
            | member add <iss> <sub> <editor|admin> [label]
            | bundle assign <iss> <sub> <bundle-slug> [label]
            | owner bind <slug> <iss> <sub>
            | seed <seed.json>
            | backup <dest.db>]
```

## App ownership

The creator owns the internal app. Once the service is live, the active owner receives its `admin` role. Removing a bundle or publishing the app keeps ownership intact. The Hub checks the issuer and subject together. External providers and services with separate membership lists still enforce their own access rules.

1. Save a private draft. A Hub admin verifies the MCP endpoint and activates it privately or publishes it. Only live internal MCP resources receive roles from the Hub.
2. In the app details, choose **Transfer ownership**. Choose an active member. Use the new owner’s ID and issuer from the Account menu. The current owner or a Hub admin can also call `app_transfer_ownership` with `slug`, `iss` and `sub`. The transfer is audited. Independent grants and bundles stay in place.
3. Before calling `member_revoke`, transfer all their apps, including drafts and archived entries. For an urgent suspension, choose **Approvals & Access → Suspend** or call `member_suspend` with `suspended: true`. Set it to `false` to restore access. You cannot suspend yourself or the last active Hub admin. The Hub blocks that member’s requests and stops supplying roles for new tokens. Previously issued tokens can remain valid until expiry. Disable the account at its identity provider and revoke independent service memberships separately.

## Owner migration and activity

Before upgrading, back up the database. Existing apps without a verified owner issuer stay under admin control. After checking the original identity, run `mstack-hub owner bind <slug> <iss> <sub>` with the service stopped. Only an existing member with the matching legacy subject can be bound. New apps record both identifiers. Check existing private live endpoints before upgrading. An existing explicit denial stays in force until a Hub admin removes it.

Activity counts successful role lookups during token issuance. It does not measure tool calls. The review period starts at publication (existing live apps use their previous update date). Keep active restarts the period without recording usage. Only admins can archive an app. There is no automatic archive or deletion.

## Configuration

[Compose](compose.yaml) takes `MSTACK_HUB_DOMAIN` for HTTPS routing, `MSTACK_HUB_URL` for the public origin and `AUTH_ISSUERS` for trusted issuers. It passes the public origin to Rust as `MSTACK_URL`. On Auth, `MSTACK_HUB_URL` must be reachable from the Auth process.
- `MSTACK_HUB_CONFIG_FILE` points to public UI configuration. Compose mounts `MSTACK_HUB_CONFIG_DIR` (default `./config`) read-only at `/config` and reads `/config/hub-config.json`. Keep secrets out of this directory.
- `MSTACK_URL` · Public base URL (e.g. `https://hub.example.com`)
- `AUTH_ISSUERS` · Comma-separated trusted OAuth 2.1 issuer URLs
- `MSTACK_HUB_SECRET` · Shared secret for `mstack-auth` calls to `/internal/role` and `/internal/resources`
- `MSTACK_DATA_DIR` · Data directory for `hub.db` and `backups/` (default `./data`)
- `MSTACK_SKILLS_DIR` · Directory containing MCP skills (default `./skills`)
- `MSTACK_WEB_DIR` · Built Vite SPA directory served at `/` (default `./web/dist`, `/app/web` in Docker)
- `MSTACK_HUB_WEB_CLIENT_ID` · Optional pre-registered OAuth 2.1 public `client_id` for the web UI (auto-registers via DCR if omitted)
- `MSTACK_HUB_ORG_NAME` · Display name shown in the web UI and OAuth metadata (default `mstack Hub`)
- `MSTACK_HUB_THEME_CSS` · Optional path to a mounted CSS file served at `/theme.css` to override `shadcn/ui` tokens (e.g. corporate brand theme) without forking
- `MSTACK_EVENT_URL` / `MSTACK_EVENT_SECRET` · Optional HMAC-SHA256 webhook receiver for outbox events

## Ecosystem

- **[mstack.mext.at](https://mstack.mext.at)** · Architecture overview, diagrams, and product walkthrough
- **[`markustripp/mstack`](https://github.com/markustripp/mstack)** · Core Rust MCP backend stack (`rmcp`, Turso, Better Auth, Uncloud)
- **[Headcode CMS](https://headcodecms.com)** ([`headcodecms/headcodecms`](https://github.com/headcodecms/headcodecms)) · Single-tenant agentic web CMS built on `mstack`
- **[mext.at](https://mext.at)** · Articles and notes by Markus Tripp

## License

MIT
