---
name: access
description: Administer role bundles, per-user allow/deny overrides, time-limited grants, zero-PII invites, and access requests.
---

# Access & Role Administration (Hub Admins)

`mstack-hub` stores zero PII — users are identified strictly by `(iss, sub)` with optional non-PII labels (e.g. `Anna · Marketing`).

## Effective Role Precedence

For every `(iss, sub, app_slug)`:
1. **Explicit `grants` override** (if not expired): `deny` revokes access completely; `allow` grants the exact role.
2. **Role Bundles** (`user_bundles` -> `bundle_apps`): when a user has multiple bundles covering the same app, the highest-privilege role according to the app's ordered `roles` array wins.

`mstack-auth` queries `/internal/role` when issuing OAuth 2.1 access tokens (RFC 9068) and embeds the effective `role` claim automatically.

## Common Admin Tasks

- **Onboard a new teammate:** Create a bundle first if needed (`bundle_upsert`), then call `invite_create` with `role: "editor"`, a non-PII `label`, and `bundles: ["marketing"]`. Send the one-time token out-of-band (it is shown only once).
- **Review requests:** Call `access_requests_list` with `status: "pending"`, then `access_request_resolve` (`approve` or `deny`, optionally with `expires_in_hours` for temporary access).
- **Just-in-time access:** Call `grant_set` with `effect: "allow"` and `expires_in_hours: 48` (e.g. launch weekend).
- **Emergency revoke:** Call `grant_set` with `effect: "deny"` for a single app, or `member_revoke` to remove the user from the Hub and clear all their bundles and grants.
- **Revoke an open invite:** Call `invite_revoke` with the invite `id` from `members_list`.
- **Promote a draft app to the organization:** Inspect the private draft via `app_get` first and briefly confirm with the reviewer:
  - What `roles` does the app define, and which actions (if any) are accessible to all authenticated users?
  - Is the app protected via Better Auth roles/membership, network restrictions (company IP / VPN), or intentionally public?
  Then call `app_publish` with `visibility: "public"` and `status: "live"`.
