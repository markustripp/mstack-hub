# mstack Hub — Agent Guide

Single-tenant Rust MCP service built on `markustripp/mstack` (`axum`, `rmcp 3.11` with `skills-fs`, native embedded `turso 0.9`, multi-issuer JWKS `sub`-only auth).

## Rules

- Prefer the simplest solution; keep `mstack-hub` a thin catalog, access, and onboarding service (no MCP traffic proxy, no container runtime/CI, no secrets vault, zero PII).
- Keep `src/kit/*` aligned with `markustripp/mstack` (`mstack.json`).
- Plain functions and structs; inline SQL next to its use; `BEGIN CONCURRENT` via `kit::db::transaction` for multi-statement writes; no `unwrap()`/`expect()` on the request path.
- Before a commit: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
- `node scripts/smoke.mjs [mcp-url]` must pass locally and after each deploy.
