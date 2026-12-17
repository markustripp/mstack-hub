# mstack Hub — Agent Guide

Single-tenant 1-container Rust MCP service + embedded Vite SPA built on `markustripp/mstack` (`axum`, `rmcp 3.11` with `skills-fs`, native embedded `turso 0.9`, multi-issuer JWKS `sub`-only auth, zero-PII `mstack::audit` tool logs, `src/kit/spa.rs` serving `web/dist`).

## Rules

- Prefer MCP standards and existing SDK and client features. Let clients search connected tools. Keep the Hub focused on finding services and managing access.
- Prefer the simplest solution; keep `mstack-hub` a thin catalog, access, and onboarding service (no MCP traffic proxy, no container runtime/CI, no secrets vault, zero PII).
- Keep `src/kit/*` aligned with `markustripp/mstack` (`mstack.json`).
- Plain functions and structs; inline SQL next to its use; `BEGIN CONCURRENT` via `kit::db::transaction` for multi-statement writes; start tool handlers via `audit::begin(...)`; no `unwrap()`/`expect()`/`panic!`/`todo!` outside tests (enforced by `[lints.clippy]` + `clippy.toml`).
- Embedded UI in `web/`: Vite + React + Tailwind v4 + `shadcn/ui` (`--base ui-sdk`, preset `luma`) + TanStack Query. Keep ESLint guardrails intact (no `useEffect` in UI components; all `fetch` calls isolated in `src/api/`).
- Before a commit:
  - Rust: `cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test`
  - Web: `cd web && npm run lint && npm run typecheck && npm run build`
- `node scripts/smoke.mjs [mcp-url]` must pass locally and after each deploy.
