# mstack Hub — Agent Guide

Single-tenant 1-container Rust MCP service + embedded Vite SPA built on `markustripp/mstack` (`axum`, `rmcp 3.11` with `skills-fs`, `sqlx 0.9` on PostgreSQL 19 in its own database via `DATABASE_URL`, multi-issuer JWKS `sub`-only auth, zero-PII `mstack::audit` tool logs, `src/kit/spa.rs` serving `web/dist`).

## Rules

- Prefer MCP standards and existing SDK and client features. Let clients search connected tools. Keep the Hub focused on finding services and managing access.
- **Simple, fast, secure.** mstack must remain fully functional without mstack-hub. The Hub simplifies discovery, configuration, access management and governance across multiple applications. Keep mstack-audit and agent frameworks optional.
- **Separation of concerns.** Prefer deep modules with small interfaces. Keep each decision in one place. For example, the Hub publishes public design files. The mstack starter owns source selection, validation and installation. Apps use local files.
- **Build business capabilities independently of the agents that use them.** Keep catalog entries and grants independent of any client or workflow engine. Each service owns its business rules, authorization and audit.
- **Every consequential action must be attributable, explainable and verifiable.** Record the caller, authority, target and outcome. Workflows link the decision and approval to the actual effect. Keep secrets, personal details and raw prompts out of logs.
- Prefer the simplest solution; keep `mstack-hub` a thin catalog, access, and onboarding service (no MCP traffic proxy, no container runtime/CI, no secrets vault, zero PII).
- Keep `src/kit/*` aligned with `markustripp/mstack` (`mstack.json`).
- Plain functions and structs; inline SQL next to its use; SQLx transactions (`catalog_write(&db)`) for multi-statement writes; start tool handlers via `audit::begin(...)`; no `unwrap()`/`expect()`/`panic!`/`todo!` outside tests (enforced by `[lints.clippy]` + `clippy.toml`).
- Embedded UI in `web/`: Vite + React + Tailwind v4 + `shadcn/ui` (`--base ui-sdk`, preset `luma`) + TanStack Query. Keep ESLint guardrails intact (no `useEffect` in UI components; all `fetch` calls isolated in `src/api/`).
- Before a commit:
  - Rust: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && TEST_DATABASE_URL=<disposable-pg-url> cargo test`
  - Web: `cd web && pnpm lint && pnpm typecheck && pnpm build`
- `node scripts/smoke.mjs [mcp-url]` must pass locally and after each deploy.
