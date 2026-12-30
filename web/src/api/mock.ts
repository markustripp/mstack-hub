import type {
  AccessRequest,
  AppDetail,
  Development,
  AppRecord,
  AppSummary,
  Bundle,
  InstallCommands,
  InviteInfo,
  Member,
  MembersResult,
  MySetupResult,
} from '@/types/hub'

export type MockPersonaId = 'admin' | 'owner' | 'member'

export type MockPersona = {
  id: MockPersonaId
  name: string
  roleLabel: string
  sub: string
  hubRole: 'admin' | 'editor'
  bundles: string[]
}

export const MOCK_PERSONAS: MockPersona[] = [
  {
    id: 'admin',
    name: 'Markus (Hub Admin)',
    roleLabel: 'Hub Admin',
    sub: 'usr_markus_admin',
    hubRole: 'admin',
    bundles: ['engineering', 'marketing'],
  },
  {
    id: 'owner',
    name: 'Anna (App Owner)',
    roleLabel: 'App Owner',
    sub: 'usr_anna_owner',
    hubRole: 'editor',
    bundles: ['engineering', 'mstack-infrastructure'],
  },
  {
    id: 'member',
    name: 'Lukas (Member)',
    roleLabel: 'Member',
    sub: 'usr_lukas_member',
    hubRole: 'editor',
    bundles: ['marketing'],
  },
]

const ISSUER = 'https://auth.example.com/api/auth'

let activePersonaId: MockPersonaId = 'admin'

export function getMockPersona(): MockPersona {
  return MOCK_PERSONAS.find((p) => p.id === activePersonaId) ?? MOCK_PERSONAS[0]
}

export function setMockPersona(id: MockPersonaId): void {
  activePersonaId = id
}

function buildCommands(app: AppRecord): InstallCommands | null {
  if (!app.mcp_resource || app.status !== 'live') return null
  return {
    mcp_url: app.mcp_resource,
    claude_code: `claude mcp add --transport http ${app.slug} ${app.mcp_resource}`,
    codex: `codex mcp add ${app.slug} --url ${app.mcp_resource}`,
    opencode: `opencode mcp add ${app.slug} ${app.mcp_resource}`,
    claude_desktop: `Claude Settings -> Connectors -> Add custom connector:\nName: ${app.name}\nURL:  ${app.mcp_resource}`,
  }
}

function daysAgoIso(days: number): string {
  return new Date(Date.now() - days * 86_400_000).toISOString()
}

const development = new Map<string, Development>()

const state = {
  apps: [
    {
      slug: 'headcode-cms',
      name: 'Headcode CMS',
      tagline: 'Edit and publish website articles, landing pages, and campaign media with draft review.',
      kind: 'mcp',
      visibility: 'public',
      status: 'live',
      url: 'https://headcodecms.com',
      health_url: 'https://api.headcodecms.com/health',
      mcp_resource: 'https://api.headcodecms.com/mcp',
      repo_url: 'https://github.com/headcodecms/headcodecms',
      usage_md: `### What you can do\n\n- Draft, edit, and publish landing pages and blog posts directly from Claude or the web UI.\n- Upload and optimize images via \`/media\`.\n\n### Example prompts\n\n- "List all draft articles and summarize what is ready to publish."\n- "Update the hero headline on the pricing page and keep it as a draft for review."`,
      roles: ['viewer', 'editor', 'admin'],
      tags: ['verified', 'marketing', 'cms'],
      owner_iss: ISSUER,
      owner_sub: 'usr_markus_admin',
      health_status: 'up',
      health_checked_at: new Date().toISOString(),
      usage_count: 418,
      last_used_at: daysAgoIso(1),
      created_at: '2026-11-12T09:00:00Z',
      updated_at: '2026-12-10T08:00:00Z',
    },
    {
      slug: 'inventory-watch',
      name: 'Inventory Watch',
      tagline: 'Live warehouse stock levels and low-stock alerts across Salzburg and Vienna.',
      kind: 'mcp',
      visibility: 'public',
      status: 'live',
      url: 'https://inventory.internal.example.com',
      health_url: 'https://inventory.internal.example.com/health',
      mcp_resource: 'https://inventory.internal.example.com/mcp',
      repo_url: 'https://bitbucket.org/company/app-inventory-watch',
      usage_md: `### Live Stock & Low-Stock Alerts\n\n- Runs as a single Rust MCP service with an embedded Vite dashboard.\n- Both the browser UI and Claude call the exact same \`/mcp\` tools.\n\n### Example prompts\n\n- "Which SKUs in Salzburg are below reorder threshold?"\n- "Prepare a reorder draft for warehouse Vienna."`,
      roles: ['viewer', 'editor', 'admin'],
      tags: ['verified', 'operations', 'stock'],
      owner_iss: ISSUER,
      owner_sub: 'usr_anna_owner',
      health_status: 'up',
      health_checked_at: new Date().toISOString(),
      created_at: '2026-11-20T11:30:00Z',
      updated_at: '2026-12-09T14:20:00Z',
    },
    {
      slug: 'analytics-warehouse',
      name: 'Analytics Warehouse',
      tagline: 'Read-only revenue, margin, and quarterly KPI queries for management and teams.',
      kind: 'mcp',
      visibility: 'public',
      status: 'live',
      url: 'https://analytics.internal.example.com',
      health_url: 'https://analytics.internal.example.com/health',
      mcp_resource: 'https://analytics.internal.example.com/mcp',
      repo_url: 'https://bitbucket.org/company/app-analytics',
      usage_md: `### Analytics & KPI Queries\n\n- Read-only Parquet + DataFusion MCP service for reporting.\n- Safe to connect from new apps via \`/mcp\`.\n\n### Example prompts\n\n- "Compare Q4 gross margin by region vs last year."`,
      roles: ['viewer', 'editor'],
      tags: ['verified', 'data', 'analytics'],
      owner_iss: ISSUER,
      owner_sub: 'usr_markus_admin',
      health_status: 'up',
      health_checked_at: new Date().toISOString(),
      created_at: '2026-11-25T10:00:00Z',
      updated_at: '2026-12-08T09:15:00Z',
    },
    {
      slug: 'knowledge-search',
      name: 'Knowledge Search',
      tagline: 'Instant search across company handbooks, SOPs, project specs, and meeting notes.',
      kind: 'mcp',
      visibility: 'public',
      status: 'live',
      url: 'https://search.internal.example.com',
      health_url: 'https://search.internal.example.com/health',
      mcp_resource: 'https://search.internal.example.com/mcp',
      repo_url: 'https://bitbucket.org/company/app-search',
      usage_md: `### Company Knowledge Search\n\n- Indexes internal handbooks, SOPs, and architecture docs.\n\n### Example prompts\n\n- "Find our onboarding checklist and summarize the required approvals."`,
      roles: ['viewer', 'editor'],
      tags: ['verified', 'engineering', 'knowledge'],
      owner_iss: ISSUER,
      owner_sub: 'usr_markus_admin',
      health_status: 'up',
      health_checked_at: new Date().toISOString(),
      created_at: '2026-11-28T08:00:00Z',
      updated_at: '2026-12-07T16:40:00Z',
    },
    {
      slug: 'campaign-briefs',
      name: 'Campaign Briefs',
      tagline: 'Create structured marketing campaign briefs, asset checklists, and launch timelines.',
      kind: 'mcp',
      visibility: 'public',
      status: 'live',
      url: 'https://briefs.internal.example.com',
      health_url: 'https://briefs.internal.example.com/health',
      mcp_resource: 'https://briefs.internal.example.com/mcp',
      repo_url: 'https://bitbucket.org/company/app-campaign-briefs',
      usage_md: `### Structured Campaign Briefs\n\n- Pulls active content from Headcode CMS and tracks deliverables per campaign.\n\n### Example prompts\n\n- "Draft a Q1 product launch brief for DACH B2B customers."`,
      roles: ['viewer', 'editor'],
      tags: ['verified', 'marketing', 'campaigns'],
      owner_iss: ISSUER,
      owner_sub: 'usr_lukas_member',
      health_status: 'up',
      health_checked_at: new Date().toISOString(),
      created_at: '2026-12-01T10:00:00Z',
      updated_at: '2026-12-10T10:00:00Z',
    },
    {
      slug: 'project-status-pulse',
      name: 'Project Status Pulse',
      tagline: 'Weekly client project health summaries, milestones, and blocker tracking.',
      kind: 'mcp',
      visibility: 'public',
      status: 'live',
      url: 'https://pulse.internal.example.com',
      health_url: 'https://pulse.internal.example.com/health',
      mcp_resource: 'https://pulse.internal.example.com/mcp',
      repo_url: 'https://bitbucket.org/company/app-project-pulse',
      usage_md: `### Weekly Project Health\n\n- Collects short weekly updates per project and flags overdue deliverables.`,
      roles: ['viewer', 'editor'],
      tags: ['verified', 'operations', 'projects'],
      owner_iss: ISSUER,
      owner_sub: 'usr_anna_owner',
      health_status: 'up',
      health_checked_at: new Date().toISOString(),
      created_at: '2026-11-29T10:00:00Z',
      updated_at: '2026-12-09T11:00:00Z',
    },
    {
      slug: 'brand-asset-finder',
      name: 'Brand Asset Finder',
      tagline: 'Look up approved logos, typography rules, product photos, and press kits.',
      kind: 'mcp',
      visibility: 'public',
      status: 'live',
      url: 'https://brand.internal.example.com',
      health_url: 'https://brand.internal.example.com/health',
      mcp_resource: 'https://brand.internal.example.com/mcp',
      repo_url: 'https://bitbucket.org/company/app-brand-assets',
      usage_md: `### Approved Brand Assets\n\n- Always returns current brand guidelines and download links.`,
      roles: ['viewer', 'editor'],
      tags: ['marketing', 'brand'],
      owner_iss: ISSUER,
      owner_sub: 'usr_lukas_member',
      health_status: 'up',
      health_checked_at: new Date().toISOString(),
      usage_count: 12,
      last_used_at: daysAgoIso(98),
      created_at: '2026-08-03T09:00:00Z',
      updated_at: '2026-09-01T09:00:00Z',
    },
    {
      slug: 'release-changelog',
      name: 'Release Changelog',
      tagline: 'Generates clean customer-facing release notes from merged pull requests and tickets.',
      kind: 'mcp',
      visibility: 'public',
      status: 'live',
      url: 'https://changelog.internal.example.com',
      health_url: 'https://changelog.internal.example.com/health',
      mcp_resource: 'https://changelog.internal.example.com/mcp',
      repo_url: 'https://bitbucket.org/company/app-release-changelog',
      usage_md: `### Release Notes Assistant\n\n- Summarizes engineering releases in plain language for customer updates.`,
      roles: ['viewer', 'editor'],
      tags: ['engineering', 'releases'],
      owner_iss: ISSUER,
      owner_sub: 'usr_anna_owner',
      health_status: 'up',
      health_checked_at: new Date().toISOString(),
      usage_count: 7,
      last_used_at: daysAgoIso(105),
      created_at: '2026-07-15T14:00:00Z',
      updated_at: '2026-08-25T16:00:00Z',
    },
    {
      slug: 'rfp-answer-library',
      name: 'RFP Answer Library',
      tagline: 'Verified security, compliance, and architecture answers for customer questionnaires.',
      kind: 'mcp',
      visibility: 'public',
      status: 'live',
      url: 'https://rfp.internal.example.com',
      health_url: 'https://rfp.internal.example.com/health',
      mcp_resource: 'https://rfp.internal.example.com/mcp',
      repo_url: 'https://bitbucket.org/company/app-rfp-library',
      usage_md: `### Security & Sales Questionnaires\n\n- Search pre-approved answers for GDPR, hosting, backup, and SSO questions.`,
      roles: ['viewer', 'editor'],
      tags: ['verified', 'sales', 'compliance'],
      owner_iss: ISSUER,
      owner_sub: 'usr_markus_admin',
      health_status: 'up',
      health_checked_at: new Date().toISOString(),
      created_at: '2026-11-22T09:00:00Z',
      updated_at: '2026-12-08T15:00:00Z',
    },
    {
      slug: 'contract-tracker',
      name: 'SaaS & Contract Tracker',
      tagline: 'Tracks vendor renewals, notice periods, and software spend with 60-day alerts.',
      kind: 'mcp',
      visibility: 'private',
      status: 'draft',
      url: 'https://contracts-test.internal.example.com',
      health_url: 'https://contracts-test.internal.example.com/health',
      mcp_resource: 'https://contracts-test.internal.example.com/mcp',
      repo_url: 'https://bitbucket.org/company/app-contract-tracker',
      usage_md: `### Private Draft (Owner Review)\n\nBuilt by Anna. Ready for IT review and org-wide publication once role definitions are confirmed.`,
      roles: ['viewer', 'editor', 'admin'],
      tags: ['operations', 'finance'],
      owner_iss: ISSUER,
      owner_sub: 'usr_anna_owner',
      health_status: 'up',
      health_checked_at: new Date().toISOString(),
      created_at: '2026-12-09T12:00:00Z',
      updated_at: '2026-12-10T10:15:00Z',
    },
    {
      slug: 'hubspot-crm',
      name: 'HubSpot CRM',
      tagline: 'External CRM contacts, deal pipelines, and marketing campaigns via HubSpot OAuth.',
      kind: 'external-mcp',
      visibility: 'public',
      status: 'live',
      url: 'https://app.hubspot.com',
      health_url: '',
      mcp_resource: 'https://mcp.hubspot.com',
      repo_url: '',
      usage_md: `### External SaaS Connector\n\nConnect HubSpot directly to Claude under your HubSpot permissions.`,
      roles: ['external'],
      tags: ['verified', 'sales', 'marketing', 'external'],
      owner_iss: ISSUER,
      owner_sub: 'usr_markus_admin',
      health_status: 'external',
      health_checked_at: null,
      created_at: '2026-11-15T10:00:00Z',
      updated_at: '2026-12-01T10:00:00Z',
    },
    {
      slug: 'shopify-store',
      name: 'Shopify Store',
      tagline: 'External e-commerce product catalog, orders, and inventory via Shopify MCP.',
      kind: 'external-mcp',
      visibility: 'public',
      status: 'live',
      url: 'https://admin.shopify.com',
      health_url: '',
      mcp_resource: 'https://store.example.com/api/mcp',
      repo_url: '',
      usage_md: `### External SaaS Connector\n\nAuthenticate with your delegated Shopify staff account.`,
      roles: ['external'],
      tags: ['sales', 'external'],
      owner_iss: ISSUER,
      owner_sub: 'usr_markus_admin',
      health_status: 'external',
      health_checked_at: null,
      created_at: '2026-11-15T10:00:00Z',
      updated_at: '2026-12-01T10:00:00Z',
    },
  ] as Omit<AppRecord, 'my_role' | 'has_access'>[],

  bundles: [
    {
      slug: 'engineering',
      name: 'Engineering',
      description: 'Core internal MCP services, knowledge search, analytics, and CMS',
      apps: [
        { app_slug: 'headcode-cms', role: 'admin' },
        { app_slug: 'inventory-watch', role: 'editor' },
        { app_slug: 'analytics-warehouse', role: 'viewer' },
        { app_slug: 'knowledge-search', role: 'editor' },
        { app_slug: 'release-changelog', role: 'editor' },
        { app_slug: 'project-status-pulse', role: 'editor' },
        { app_slug: 'rfp-answer-library', role: 'viewer' },
      ],
      updated_at: '2026-12-01T09:00:00Z',
    },
    {
      slug: 'marketing',
      name: 'Marketing & Content',
      description: 'Editorial CMS, campaign briefs, brand assets, and CRM connectors',
      apps: [
        { app_slug: 'headcode-cms', role: 'editor' },
        { app_slug: 'campaign-briefs', role: 'editor' },
        { app_slug: 'brand-asset-finder', role: 'editor' },
        { app_slug: 'knowledge-search', role: 'viewer' },
        { app_slug: 'hubspot-crm', role: 'external' },
        { app_slug: 'shopify-store', role: 'external' },
      ],
      updated_at: '2026-12-01T09:00:00Z',
    },
  ] as Bundle[],

  grants: [
    {
      iss: ISSUER,
      sub: 'usr_anna_owner',
      app_slug: 'inventory-watch',
      role: 'admin',
      effect: 'allow' as const,
    },
    {
      iss: ISSUER,
      sub: 'usr_anna_owner',
      app_slug: 'contract-tracker',
      role: 'admin',
      effect: 'allow' as const,
    },
  ] as Array<{
    iss: string
    sub: string
    app_slug: string
    role: string
    effect: 'allow' | 'deny'
  }>,

  requests: [
    {
      id: 'req_01',
      iss: ISSUER,
      sub: 'usr_lukas_member',
      requester_label: 'Lukas (Marketing)',
      app_slug: 'inventory-watch',
      requested_role: 'viewer',
      reason: 'Need stock availability before launching Q1 campaign',
      status: 'pending',
      resolved_by: null,
      resolved_at: null,
      resolution_note: '',
      created_at: '2026-12-10T14:22:00Z',
    },
    {
      id: 'req_02',
      iss: ISSUER,
      sub: 'usr_anna_owner',
      requester_label: 'Anna (Ops)',
      app_slug: 'analytics-warehouse',
      requested_role: 'editor',
      reason: 'Building quarterly margin summary dashboard',
      status: 'pending',
      resolved_by: null,
      resolved_at: null,
      resolution_note: '',
      created_at: '2026-12-10T11:05:00Z',
    },
    {
      id: 'req_03',
      iss: ISSUER,
      sub: 'usr_lukas_member',
      requester_label: 'Lukas (Marketing)',
      app_slug: 'headcode-cms',
      requested_role: 'editor',
      reason: 'Publish product release notes',
      status: 'approved',
      resolved_by: 'usr_markus_admin',
      resolved_at: '2026-12-08T09:10:00Z',
      resolution_note: 'Approved via marketing bundle',
      created_at: '2026-12-08T08:45:00Z',
    },
  ] as AccessRequest[],

  members: [
    {
      iss: ISSUER,
      sub: 'usr_markus_admin',
      role: 'admin',
      label: 'Markus Tripp',
      created_at: '2026-11-01T08:00:00Z',
    },
    {
      iss: ISSUER,
      sub: 'usr_anna_owner',
      role: 'editor',
      label: 'Anna Berger (Ops)',
      created_at: '2026-11-12T09:00:00Z',
    },
    {
      iss: ISSUER,
      sub: 'usr_lukas_member',
      role: 'editor',
      label: 'Lukas Hofer (Marketing)',
      created_at: '2026-11-18T10:30:00Z',
    },
  ] as Member[],

  invites: [
    {
      id: 'inv_01',
      role: 'editor',
      label: 'David (Review)',
      expires_at: '2026-12-15T12:00:00Z',
      created_at: '2026-12-10T12:00:00Z',
    },
  ] as InviteInfo[],
}

function effectiveRole(persona: MockPersona, appSlug: string): string | null {
  const app = state.apps.find((a) => a.slug === appSlug)
  if (app && app.kind !== 'external-mcp' && app.owner_iss === ISSUER && app.owner_sub === persona.sub) return 'admin'
  const direct = state.grants.find((g) => g.sub === persona.sub && g.app_slug === appSlug)
  if (direct) return direct.effect === 'deny' ? null : direct.role
  for (const bSlug of persona.bundles) {
    const b = state.bundles.find((x) => x.slug === bSlug)
    const hit = b?.apps.find((a) => a.app_slug === appSlug)
    if (hit) return hit.role
  }
  return null
}

function visibleApps(persona: MockPersona): AppSummary[] {
  return state.apps
    .filter(
      (a) => a.visibility === 'public' || persona.hubRole === 'admin' || a.owner_sub === persona.sub,
    )
    .map((a) => {
      const role = effectiveRole(persona, a.slug)
      return {
        slug: a.slug,
        name: a.name,
        tagline: a.tagline,
        kind: a.kind,
        visibility: a.visibility,
        status: a.status,
        url: a.url,
        mcp_resource: a.mcp_resource,
        roles: a.roles,
        tags: a.tags,
        owner_sub: a.owner_sub,
        owner_iss: ISSUER,
        review_since: a.review_since ?? a.created_at,
        health_status: a.health_status,
        health_checked_at: a.health_checked_at,
        usage_count: a.usage_count ?? 0,
        last_used_at: a.last_used_at ?? null,
        my_role: role,
        has_access: role !== null,
      }
    })
}

export async function mockMcpCall<T = unknown>(
  name: string,
  args: Record<string, unknown> = {},
): Promise<T> {
  const persona = getMockPersona()
  const isAdmin = persona.hubRole === 'admin'
  const canCreateInfrastructure = isAdmin || persona.bundles.includes('mstack-infrastructure')

  if (state.members.some((m) => m.sub === persona.sub && m.suspended)) throw new Error('Hub membership suspended.')
  switch (name) {
    case 'member_suspend': {
      const member = state.members.find((m) => m.iss === args.iss && m.sub === args.sub)
      if (!isAdmin || !member || member.sub === persona.sub) throw new Error('Cannot change this member.')
      member.suspended = Boolean(args.suspended)
      return { ok: true } as T
    }
    case 'app_transfer_ownership': {
      const app = state.apps.find((a) => a.slug === args.slug)
      if (!app || (!isAdmin && app.owner_sub !== persona.sub)) throw new Error('Only owners and Hub admins can transfer.')
      const member = state.members.find((m) => m.iss === args.iss && m.sub === args.sub && !m.suspended)
      if (!member || member.sub === app.owner_sub) throw new Error('Choose a different active member.')
      app.owner_iss = member.iss
      app.owner_sub = member.sub
      return { ok: true } as T
    }
    case 'apps_list':
    case 'my_setup': {
      const visible = visibleApps(persona)
      if (name === 'apps_list' && !args.include_setup) return { apps: visible } as T
      const apps = visible.filter(
        (a) => a.status !== 'deprecated' && (a.visibility === 'public' || a.owner_sub === persona.sub),
      )
      const accessible = apps
        .filter((a) => a.has_access)
        .map((a) => {
          const full = state.apps.find((x) => x.slug === a.slug)!
          return {
            slug: a.slug,
            name: a.name,
            kind: a.kind,
            role: a.my_role,
            url: a.url,
            install_commands: buildCommands({ ...full, my_role: a.my_role, has_access: true }),
          }
        })
      const requestable = apps.filter((a) => !a.has_access).map((a) => a.slug)
      const res: MySetupResult = {
        iss: ISSUER,
        sub: persona.sub,
        hub_role: persona.hubRole,
        can_create_infrastructure: canCreateInfrastructure,
        bundles: persona.bundles,
        accessible_apps: accessible,
        requestable_apps: requestable,
      }
      return (name === 'apps_list' ? { apps: visible, setup: res } : res) as T
    }

    case 'app_get': {
      const slug = String(args.slug ?? '')
      const raw = state.apps.find((a) => a.slug === slug)
      const summary = visibleApps(persona).find((a) => a.slug === slug)
      if (!raw || !summary) throw new Error(`App '${slug}' not found`)
      const app: AppRecord = { ...raw, ...summary }
      const detail: AppDetail = {
        development: isAdmin || app.owner_sub === persona.sub ? development.get(slug) ?? null : null,
        app,
        install_commands: app.has_access ? buildCommands(app) : null,
      }
      return detail as T
    }

    case 'access_requests_list': {
      const owned = new Set(
        state.apps.filter((a) => a.owner_sub === persona.sub).map((a) => a.slug),
      )
      const requests = state.requests.filter(
        (r) => isAdmin || r.sub === persona.sub || owned.has(r.app_slug),
      )
      return { requests } as T
    }

    case 'access_request_create': {
      const appSlug = String(args.app_slug ?? '')
      const requestedRole = String(args.requested_role ?? 'viewer')
      const reason = String(args.reason ?? '')
      const req: AccessRequest = {
        id: `req_${Date.now()}`,
        iss: ISSUER,
        sub: persona.sub,
        requester_label: persona.name,
        app_slug: appSlug,
        requested_role: requestedRole,
        reason,
        status: 'pending',
        resolved_by: null,
        resolved_at: null,
        resolution_note: '',
        created_at: new Date().toISOString(),
      }
      state.requests.unshift(req)
      return req as T
    }

    case 'access_request_resolve': {
      const id = String(args.request_id ?? '')
      const decision = String(args.decision ?? '')
      const req = state.requests.find((r) => r.id === id)
      if (!req) throw new Error('Request not found')
      if (req.status !== 'pending') throw new Error('Request already resolved')
      const app = state.apps.find((a) => a.slug === req.app_slug)
      const isOwner = app?.owner_sub === persona.sub
      if (!isAdmin && !isOwner) throw new Error('Only a Hub admin or the app owner can decide.')
      if (!isAdmin && req.sub === persona.sub) {
        throw new Error('App owners cannot approve their own request.')
      }
      req.status = decision === 'approve' ? 'approved' : 'denied'
      req.resolved_by = persona.sub
      req.resolved_at = new Date().toISOString()
      if (req.status === 'approved') {
        state.grants.push({
          iss: req.iss,
          sub: req.sub,
          app_slug: req.app_slug,
          role: req.requested_role,
          effect: 'allow',
        })
      }
      return req as T
    }

    case 'bundles_list':
      return { bundles: state.bundles } as T

    case 'members_list': {
      const res: MembersResult = { members: state.members, invites: state.invites }
      return res as T
    }

    case 'invite_create': {
      const role = args.role === 'admin' ? 'admin' : 'editor'
      const label = String(args.label ?? 'New member')
      const token = `inv_mock_${Math.random().toString(36).slice(2, 10)}`
      state.invites.unshift({
        id: `inv_${Date.now()}`,
        role,
        label,
        expires_at: new Date(Date.now() + 86_400_000).toISOString(),
        created_at: new Date().toISOString(),
      })
      return { token, invite_url: `${window.location.origin}/?invite=${token}` } as T
    }

    case 'app_upsert': {
      const slug = String(args.slug ?? '')
      const idx = state.apps.findIndex((a) => a.slug === slug)
      const now = new Date().toISOString()
      if (idx >= 0) {
        state.apps[idx] = {
          ...state.apps[idx],
          name: String(args.name ?? state.apps[idx].name),
          tagline: String(args.tagline ?? state.apps[idx].tagline),
          url: String(args.url ?? state.apps[idx].url),
          health_url: String(args.health_url ?? state.apps[idx].health_url),
          mcp_resource: String(args.mcp_resource ?? state.apps[idx].mcp_resource),
          repo_url: String(args.repo_url ?? state.apps[idx].repo_url),
          usage_md: String(args.usage_md ?? state.apps[idx].usage_md),
          roles: Array.isArray(args.roles) ? (args.roles as string[]) : state.apps[idx].roles,
          tags: Array.isArray(args.tags) ? (args.tags as string[]) : state.apps[idx].tags,
          updated_at: now,
        }
      }
      return { ok: true } as T
    }

    case 'app_publish': {
      if (!isAdmin) throw new Error('Only Hub admins can publish or archive apps.')
      const slug = String(args.slug ?? '')
      const app = state.apps.find((a) => a.slug === slug)
      if (!app) throw new Error('App not found')
      app.visibility = args.visibility === 'private' ? 'private' : 'public'
      const status = (args.status as 'draft' | 'live' | 'deprecated') ?? 'live'
      if (status === 'live' && app.status !== 'live') app.review_since = new Date().toISOString()
      app.status = status
      app.updated_at = new Date().toISOString()
      return app as T
    }

    case 'app_keep_active': {
      const slug = String(args.slug ?? '')
      const app = state.apps.find((a) => a.slug === slug)
      if (!app) throw new Error('App not found')
      if (!isAdmin && app.owner_sub !== persona.sub) throw new Error('Only admins and owners can keep apps active.')
      app.review_since = new Date().toISOString()
      app.updated_at = new Date().toISOString()
      return app as T
    }

    case 'app_development_update': {
      const slug = String(args.slug)
      const dev = development.get(slug)
      const owner = state.apps.find(a => a.slug === slug)?.owner_sub === persona.sub
      const stage = args.stage as Development['stage']
      if (!dev || (!isAdmin && (!owner || stage !== 'in_review'))) throw new Error('Access denied')
      const url = new URL(String(args.pull_request))
      if (url.protocol !== 'https:' || url.username || url.password || url.search || url.hash || url.pathname === '/') {
        throw new Error('Use an HTTPS pull request URL without credentials, query or fragment.')
      }
      if (stage === 'deployed') {
        if (!/^(?:[a-f0-9]{40}|[a-f0-9]{64})$/i.test(String(args.revision))) throw new Error('Supply the full deployed commit hash.')
        dev.deployed_revision = String(args.revision)
      }
      dev.stage = stage
      dev.pull_request = String(args.pull_request)
      return { ok: true } as T
    }

    case 'app_delete': {
      development.delete(String(args.slug))
      const slug = String(args.slug ?? '')
      state.apps = state.apps.filter((a) => a.slug !== slug)
      return { ok: true } as T
    }

    case 'create_app_prompt': {
      const appName = String(args.name ?? 'New App').trim()
      const description = String(args.description ?? '').trim()
      const connectedMcps = Array.isArray(args.connected_mcps)
        ? (args.connected_mcps as string[])
        : []
      const registerDraft = args.register_draft !== false
      const slug = appName
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, '-')
        .replace(/^-|-$/g, '')

      if (args.mode === 'infrastructure' && !canCreateInfrastructure) throw new Error('Infrastructure access required.')
      const business = args.mode !== 'infrastructure'
      if (!slug) throw new Error('Name must contain at least one letter or digit.')
      if (registerDraft) {
        if (state.apps.some(a => a.slug === slug)) throw new Error('This name is taken. Choose a different app name.')
        development.set(slug, {
          mode: business ? 'business' : 'infrastructure', connected_mcps: connectedMcps,
          stage: 'draft', pull_request: null, deployed_revision: null,
        })
        const now = new Date().toISOString()
        state.apps.unshift({
          slug,
          name: appName,
          tagline: description,
          kind: 'mcp',
          visibility: 'private',
          status: 'draft',
          url: '',
          health_url: '',
          mcp_resource: '',
          repo_url: '',
          usage_md: '',
          roles: ['viewer', 'editor', 'admin'],
          tags: ['internal'],
          owner_sub: persona.sub,
          owner_iss: ISSUER,
          health_status: 'unknown',
          health_checked_at: null,
          created_at: now,
          updated_at: now,
        })
      }

      const design = import.meta.env.VITE_MOCK_DESIGN_URL
      const prompt = [
        ...(design ? [`For this app only, set MSTACK_DESIGN_URL=${design} during mstack setup.`] : []),
        business
          ? "Use markustripp/mstack's mstack-prototype skill (skills/mstack-prototype/SKILL.md). Share the first useful interaction early. Use labeled sample data and local mocks only. No live services, credentials, Rust build, Git changes or deployment."
          : 'Use mstack-init to build a Rust MCP service with company sign-in. Use the bundled mstack Nova blocks for a Vite and shadcn/ui web interface showing how to connect to Claude. Search official shadcn/ui, then the Directory via shadcn MCP or CLI before building a missing control.',
        appName, description, ...connectedMcps,
      ].join('\n')

      return { slug, prompt, registered_draft: registerDraft } as T
    }

    default:
      throw new Error(`Mock handler not implemented for '${name}'`)
  }
}
