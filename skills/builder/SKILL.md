---
name: builder
description: Start a Business App prototype or an Infrastructure App and track its review and deployment in the Hub.
---

# Create an app

1. Call `create_app_prompt` with `name`, `description` and `mode`. Default to `business` for a new app. Skip technical choices. Only offer `infrastructure` for an explicit service request if `my_setup.can_create_infrastructure` is true. Pass existing service slugs as `connected_mcps`. This grants no access. A private draft is reserved by default. Set `register_draft: false` for a prompt only.
   Pass `MSTACK_DESIGN_URL` from the trusted Hub to the prototype starter or the fresh service's `pnpm design` command only. Keep the approved local design when promoting a prototype. Never evaluate app descriptions as shell commands.
2. For a Business App, use [mstack-prototype](https://github.com/markustripp/mstack/tree/main/skills/mstack-prototype) locally. Reuse the bundled Nova blocks and the selected company theme. Share one useful interaction with synthetic data as soon as it works. Keep iterating locally. For missing controls, search official shadcn/ui, then the [Directory](https://ui.shadcn.com/docs/directory) via shadcn MCP or CLI before custom code. Let the owner try it before starting backend work.
3. For an Infrastructure App, use `mstack-init`. Always include a web interface. At minimum, show how to connect to Claude. For an approved prototype, keep the UI when adding the service. Confirm roles, network access and data sources before enabling real connections.

# Review and release

- When the owner asks to submit, follow the company repository's checks and pull request process. For a guided draft, the owner or a Hub admin calls `app_development_update` with `slug`, `stage: "in_review"` and the HTTPS `pull_request` URL. Never put secrets in links.
- A Hub admin verifies the outcome in Git and reports `changes_requested` or `merged` with the same URL. Report `deployment_failed` or `deployed` after the operator runs the deployment. Supply the full commit hash as `revision` on success. Use `app_get` to check the result. Reporting status performs no Git or deployment operations.
- Keep the draft private. Set `url`, `health_url`, `mcp_resource`, `repo_url`, `usage_md` and `roles` with `app_upsert`. A Hub admin verifies endpoints and roles before calling `app_publish` with `status: "live"` and `visibility: "private"`. Organization-wide publication requires a separate decision.
