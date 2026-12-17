---
name: access
description: Administer role bundles, per-user allow/deny overrides, time-limited grants, zero-PII invites, and access requests.
---

# Access & Role Administration (Hub Admins)

`mstack-hub` stores zero PII — users are identified strictly by `(iss, sub)` with optional non-PII labels (e.g. `Anna · Marketing`).

## Effective Role Precedence

1. A suspended member cannot use Hub tools or receive a new app role. Existing denials continue to block access until reviewed.
2. An active owner gets `admin` for their internal app. Only Hub admins can activate endpoints or publish apps. External providers control their own permissions.
3. For other users an unexpired grant overrides team bundles. Multiple bundles give the highest role in the app’s ordered role list.

## Transfer and offboarding

Use the exact issuer and subject from `my_setup` or `members_list`. The owner or a Hub admin calls `app_transfer_ownership` with `slug`, `iss`, and `sub`. The new owner must be an active member. Check separate grants and bundles after a transfer.

In an emergency, a Hub admin calls `member_suspend` with `iss`, `sub`, and `suspended` set to true. Disable the identity at the provider as well. Previously issued tokens and independent service memberships need separate attention. Transfer all apps before using `member_revoke`. To restore a member, set `suspended` to false.

## Common Admin Tasks

- **Onboard a new teammate:** Create a bundle first if needed (`bundle_upsert`), then call `invite_create` with `role: "editor"`, a non-PII `label`, and `bundles: ["marketing"]`. Send the one-time token out-of-band (it is shown only once).
- **Review requests:** Call `access_requests_list` with `status: "pending"`, then `access_request_resolve` (`approve` or `deny`, optionally with `expires_in_hours` for temporary access).
- **Just-in-time access:** Call `grant_set` with `effect: "allow"` and `expires_in_hours: 48` (e.g. launch weekend).
- For a single app, use `grant_set` with `effect` set to `deny` for a non-owner.
- **Revoke an open invite:** Call `invite_revoke` with the invite `id` from `members_list`.
- **Promote a draft app to the organization:** Inspect the private draft via `app_get` first and briefly confirm with the reviewer:
  - Do the MCP endpoint and optional HTTPS health URL belong to the approved service?
  - What `roles` does the app define, and which actions (if any) are accessible to all authenticated users?
  - Is the app protected via Better Auth roles/membership, network restrictions (company IP / VPN), or intentionally public?
  Then call `app_publish` with `visibility: "public"` and `status: "live"`.
