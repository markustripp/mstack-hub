// Server-side OAuth 2.1 + PKCE and stateless MCP client for mstack-hub.
import type { NextRequest, NextResponse } from 'next/server'

const trim = (url: string) => url.replace(/\/$/, '')

export const hubUrl = trim(
  process.env.MSTACK_HUB_URL ?? 'http://localhost:3080',
)
export const mcpUrl = `${hubUrl}/mcp`
export const issuer = `${trim(process.env.AUTH_URL ?? 'http://localhost:3081')}/api/auth`
export const clientId = process.env.MSTACK_HUB_CLIENT_ID ?? ''
export const orgName = process.env.NEXT_PUBLIC_ORG_NAME ?? 'mstack Hub'
export const scope = 'openid offline_access'

export const cookie = {
  access: 'mhub_at',
  refresh: 'mhub_rt',
  oauth: 'mhub_oauth',
} as const

const cookieOptions = {
  httpOnly: true,
  sameSite: 'lax',
  secure: process.env.NODE_ENV === 'production',
  path: '/',
} as const

export type Tokens = {
  access_token: string
  refresh_token?: string
  expires_in?: number
}

export function requestOrigin(req: NextRequest): string {
  const proto = req.headers.get('x-forwarded-proto') ?? req.nextUrl.protocol.replace(':', '')
  const host = req.headers.get('x-forwarded-host') ?? req.headers.get('host') ?? req.nextUrl.host
  return `${proto}://${host}`
}

export async function requestTokens(params: Record<string, string>) {
  const res = await fetch(`${issuer}/oauth2/token`, {
    method: 'POST',
    headers: { 'content-type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams({
      client_id: clientId,
      resource: mcpUrl,
      ...params,
    }),
    cache: 'no-store',
  })
  return res.ok ? ((await res.json()) as Tokens) : null
}

export function setTokens(res: NextResponse, tokens: Tokens) {
  res.cookies.set(cookie.access, tokens.access_token, {
    ...cookieOptions,
    maxAge: tokens.expires_in ?? 3600,
  })
  if (tokens.refresh_token) {
    res.cookies.set(cookie.refresh, tokens.refresh_token, {
      ...cookieOptions,
      maxAge: 30 * 24 * 3600,
    })
  }
}

export function clearTokens(res: NextResponse) {
  for (const name of Object.values(cookie)) {
    res.cookies.set(name, '', { ...cookieOptions, maxAge: 0 })
  }
}

export function expiresIn(token: string): number {
  try {
    const payload = JSON.parse(
      Buffer.from(token.split('.')[1], 'base64url').toString(),
    )
    return payload.exp - Date.now() / 1000
  } catch {
    return 0
  }
}

export class ToolError extends Error {
  status: number
  constructor(message: string, status = 400) {
    super(message)
    this.status = status
  }
}

export async function callTool<T = unknown>(
  token: string,
  name: string,
  args: object = {},
): Promise<T> {
  const res = await fetch(mcpUrl, {
    method: 'POST',
    headers: {
      authorization: `Bearer ${token}`,
      'content-type': 'application/json',
      accept: 'application/json, text/event-stream',
      'mcp-protocol-version': '2025-11-25',
    },
    body: JSON.stringify({
      jsonrpc: '2.0',
      id: 1,
      method: 'tools/call',
      params: { name, arguments: args },
    }),
    cache: 'no-store',
  })
  if (res.status === 401) {
    throw new ToolError('Your sign-in has expired.', 401)
  }
  const body = await res.json()
  if (body.error) {
    throw new ToolError(body.error.message ?? 'Tool call failed.', 400)
  }
  if (body.result?.isError) {
    const text =
      Array.isArray(body.result.content) && body.result.content[0]?.text
        ? String(body.result.content[0].text)
        : JSON.stringify(body.result.content)
    throw new ToolError(text, 400)
  }
  return body.result.structuredContent as T
}

export type AppKind = 'mcp' | 'webapp' | 'claude-app' | 'external-mcp'

export type InstallCommands = {
  mcp_url: string
  claude_code: string
  codex: string
  opencode: string
  claude_desktop: string
}

export type AppSummary = {
  slug: string
  name: string
  tagline: string
  kind: AppKind
  visibility: 'private' | 'public'
  status: 'draft' | 'live' | 'deprecated'
  url: string
  mcp_resource: string
  roles: string[]
  tags: string[]
  owner_sub: string
  health_status: 'up' | 'down' | 'unknown' | string
  health_checked_at: string | null
  my_role: string | null
  has_access: boolean
}

export type AppRecord = AppSummary & {
  health_url: string
  repo_url: string
  usage_md: string
  created_at: string
  updated_at: string
}

export type AppDetail = {
  app: AppRecord
  install_commands: InstallCommands | null
}

export type BundleAppMapping = {
  app_slug: string
  role: string
}

export type Bundle = {
  slug: string
  name: string
  description: string
  apps: BundleAppMapping[]
  updated_at: string
}

export type AccessRequest = {
  id: string
  iss: string
  sub: string
  requester_label: string
  app_slug: string
  requested_role: string
  reason: string
  status: 'pending' | 'approved' | 'denied'
  resolved_by: string | null
  resolved_at: string | null
  resolution_note: string
  created_at: string
}

export type SetupEntry = {
  slug: string
  name: string
  kind: AppKind
  role: string | null
  url: string
  install_commands: InstallCommands | null
}

export type MySetupResult = {
  sub: string
  hub_role: 'editor' | 'admin' | null
  bundles: string[]
  accessible_apps: SetupEntry[]
  requestable_apps: string[]
}

export type Member = {
  iss: string
  sub: string
  role: 'editor' | 'admin'
  label: string
  created_at: string
}

export type InviteInfo = {
  id: string
  role: 'editor' | 'admin'
  label: string
  expires_at: string
  created_at: string
}

export type MembersResult = {
  members: Member[]
  invites: InviteInfo[]
}
