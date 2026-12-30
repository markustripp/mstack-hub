# mstack-hub

**An internal App Store for your company's web apps, MCP services, and AI assistants.**

`mstack-hub` gives teams one catalog to discover approved apps, request access, manage role bundles, and connect internal or external MCP services directly to browsers, Claude, or ChatGPT.

[![AI Architecture: People and triggers use apps, AI chats, and workflows to call internal and external MCP services.](docs/ai-architecture.svg)](docs/ai-architecture.svg)

## Why mstack-hub?

- **One catalog for people and agents.** List internal MCP services, web apps, public websites, and external SaaS MCPs in one place — with live health checks and ready-to-use setup instructions (`my_setup`).
- **EU data sovereignty & full ownership.** Run the Hub, Auth, apps, and PostgreSQL entirely in your own EU or on-premise environment — built for GDPR and independence from the US CLOUD Act. Combine with self-hosted or EU AI inference (e.g. Hetzner in Germany) so company data never leaves your servers.
- **Safe rollout from idea to production.** Anyone can prototype an app as a private draft; admins review the PR, endpoints, and migrations before publishing it company-wide.
- **Every consequential action must be attributable, explainable and verifiable.** The Hub records access decisions. Each service is responsible for recording what it did.
- **Simple, fast, secure.** mstack must remain fully functional without mstack-hub. The Hub simplifies discovery, configuration, access management and governance across multiple applications. Keep mstack-audit and agent frameworks optional.
- **Build business capabilities independently of the agents that use them.** Web apps, AI clients and workflows can share the same MCP tools. Each service enforces its own business rules and permissions.
- **Central roles, direct traffic.** The Hub manages ownership, approvals and team role bundles. Better Auth queries the Hub when issuing tokens. Clients call services directly without routing tool traffic through the Hub.
- **Lean & self-hosted.** Runs as a single Rust container + Vite UI on Uncloud with its own PostgreSQL 19 database and zero PII.

## How it works

[![mstack-hub on Uncloud: Hub, Auth, MCP services, and private PostgreSQL 19 inside Uncloud, with Next.js websites and External SaaS outside.](docs/mstack-hub.svg)](docs/mstack-hub.svg)

1. **Draft:** Open **Create an App**, describe what you need, pick existing services, and copy the starter prompt into Claude Code or Codex. Prototypes start with sample data; turn on **Infrastructure App** (for admins or members with the `mstack-infrastructure` bundle) to build a full Rust MCP service.
   The [prototype skill](https://github.com/markustripp/mstack/tree/main/skills/mstack-prototype) shares the first useful interaction early. Agents reuse company components, search shadcn/ui and then check the [Directory](https://ui.shadcn.com/docs/directory) through shadcn MCP or the CLI before building a custom control.
2. **Review:** Submit a pull request and verify CI checks. Admins record review and deployment state in the Hub.
3. **Publish:** An admin verifies the MCP/health endpoint and publishes the app to the catalog.
4. **Grant access:** Assign team role bundles or approve access requests (`access_request_create`). Better Auth fetches roles from `/internal/role` when issuing service tokens.
5. **Connect:** Members open the web UI or connect the MCP endpoint directly to Claude, ChatGPT, or workflows.

## Deploy, CI & security updates

[![Deploy, CI & Security: Git PR to GitHub CI, Uncloud deployment with migrations, and continuous security updates.](docs/deploy-security.svg)](docs/deploy-security.svg)

The Hub does not run builds or deploy containers itself. Apps ship through GitHub CI → GHCR → Uncloud (`--migrate` with the deploy role, then `uc deploy` with the runtime role). [Daily checks](.github/workflows/security.yml) scan lockfiles and the published Hub image and compare copied modules with mstack. Review weekly Dependabot PRs and apply registry fixes with `mstack-sync`.

[All architecture diagrams](https://mstack.mext.at/#architecture) · [Download Excalidraw source](https://mstack.mext.at/diagrams/ai-architecture.excalidraw)

**Access changes.** Only a Hub admin can approve a request over an active denial. Suspending, removing or demoting an admin cancels their unredeemed invites. Reinstatement does not restore them. New invitations distinguish issuers. Reissue any outstanding member-created invites after upgrading. The migration cancels those legacy invites because the issuer is unknown. CLI and bootstrap invites remain valid.

**Upgrade from the original PostgreSQL release.** First deploy `db-postgres` 0.2.0 with the existing three migrations and the access approval fix. Keep that image for rollback. Then apply the invite migration and deploy the updated Hub. The original 0.1.0 runtime refuses any newer schema. Test the previous image against the upgraded schema before rollout. Do not run `--migrate` during rollback.

## Run locally

Requires adjacent checkouts of `mstack` and `mstack-hub`, Node.js 26 LTS (26.15.1 or later), pnpm 12.18.0, Rust, and a local PostgreSQL 19 container with `auth` and `hub` databases (`AUTH_MIGRATION_URL`, `AUTH_DATABASE_URL`, `HUB_MIGRATION_URL`, `HUB_DATABASE_URL`).

**1. Start Auth** (from `../mstack/services/auth`):

```bash
pnpm install --frozen-lockfile && (cd web && pnpm install --frozen-lockfile && pnpm build)
DATABASE_URL="$AUTH_MIGRATION_URL" node server.mjs --migrate
DATABASE_URL="$AUTH_DATABASE_URL" BETTER_AUTH_SECRET="$(openssl rand -hex 32)" \
  MCP_RESOURCES=http://localhost:3080/mcp node server.mjs
```

**2. Start Hub** (from this repo):

```bash
(cd web && pnpm install --frozen-lockfile && pnpm build)
DATABASE_URL="$HUB_MIGRATION_URL" cargo run -- --migrate
DATABASE_URL="$HUB_DATABASE_URL" cargo run -- serve
```

Open [http://localhost:3080](http://localhost:3080). On first start without an admin, the Hub writes a 24-hour one-time invite to `data/bootstrap-invite.txt`. Run `node scripts/smoke.mjs http://localhost:3080/mcp` to verify public endpoints.

To issue roles for other services, set a shared `MSTACK_HUB_SECRET` on both Auth and Hub, and set `MSTACK_HUB_URL=http://localhost:3080` on Auth.

## CLI

```text
mstack-hub [serve | --migrate
            | invite create <editor|admin> [label]
            | member add <iss> <sub> <editor|admin> [label]
            | bundle assign <iss> <sub> <bundle-slug> [label]
            | seed <seed.json>]
```

## Configuration

| Variable | Purpose |
| --- | --- |
| `MSTACK_URL` | Public base URL (e.g. `https://hub.example.com`) |
| `AUTH_ISSUERS` | Comma-separated trusted OAuth 2.1 issuer URLs |
| `MSTACK_HUB_SECRET` | Shared secret for Better Auth calls to `/internal/role` and `/internal/resources` |
| `DATABASE_URL` | PostgreSQL 19 URL for the Hub database (use a restricted runtime role; run `--migrate` with the deploy role first) |
| `MSTACK_DB_POOL_SIZE` | Optional SQLx pool size (default `2`) |
| `MSTACK_DATA_DIR` | Runtime files such as `bootstrap-invite.txt` (default `./data`) |
| `MSTACK_SKILLS_DIR` | MCP skills directory (default `./skills`) |
| `MSTACK_WEB_DIR` | Built Vite SPA directory (default `./web/dist`, `/app/web` in Docker) |
| `MSTACK_HUB_CONFIG_FILE` | Public UI config file (Compose mounts `./config` read-only at `/config`) |
| `MSTACK_HUB_ORG_NAME` | Organization display name in UI and OAuth metadata (default `mstack Hub`) |
| `MSTACK_HUB_WEB_CLIENT_ID` | Optional pre-registered OAuth 2.1 `client_id` for the web UI (auto-registers via DCR if omitted) |
| `MSTACK_HUB_THEME_CSS` | Optional mounted CSS file served at `/theme.css` for custom branding |
| `MSTACK_HUB_UI_CONFIG` | Optional public shadcn registry file read at startup and served at `/components.json` |
| `MSTACK_EVENT_URL` / `MSTACK_EVENT_SECRET` | Optional HMAC-SHA256 webhook receiver for outbox events |

### Share a company design

Business and Infrastructure App prompts include the Hub's public `MSTACK_URL` as `MSTACK_DESIGN_URL`. The mstack starter saves the design during setup. Employees need no local theme configuration. Existing apps keep their copy.

Compose mounts `./config` read-only. Place a self-contained `theme.css` and a public `components.json` there and set the following variables before starting the Hub.

```sh
MSTACK_HUB_THEME_CSS=/config/theme.css
MSTACK_HUB_UI_CONFIG=/config/components.json
```

```json
{ "registries": { "@company": "https://design.example.org/r/{name}.json" } }
```

Both files are optional and public. The Hub publishes only registry URLs. Use HTTPS templates with `{name}` in the path. Keep tokens, query parameters, headers and private registry configuration out of these files. Serve the registry items on a static host. The starter installs no component code automatically.

A standalone mstack app can use [the same files](https://github.com/markustripp/mstack#company-design) on any trusted HTTPS server. For local mock prompts, set `VITE_MOCK_DESIGN_URL` to that server or a local Hub. Without it, the mock uses the starter's local defaults.

## Ecosystem

- **[mstack.mext.at](https://mstack.mext.at)** · Architecture overview, diagrams, and product walkthrough
- **[`markustripp/mstack`](https://github.com/markustripp/mstack)** · Core Rust MCP starter kit (`rmcp`, PostgreSQL 19, Better Auth, Uncloud)
- **[Headcode CMS](https://headcodecms.com)** ([`headcodecms/headcodecms`](https://github.com/headcodecms/headcodecms)) · Single-tenant agentic CMS built on `mstack`
- **[mext.at](https://mext.at)** · Articles and architecture notes

## License

MIT
