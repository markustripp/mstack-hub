import { NextResponse, type NextRequest } from 'next/server'

import {
  callTool,
  clearTokens,
  cookie,
  expiresIn,
  requestTokens,
  setTokens,
  ToolError,
} from '@/lib/hub'

const ALLOWED_TOOLS = new Set([
  'apps_list',
  'app_get',
  'app_upsert',
  'app_publish',
  'app_delete',
  'my_setup',
  'create_app_prompt',
  'access_request_create',
  'access_requests_list',
  'access_request_resolve',
  'bundles_list',
  'bundle_upsert',
  'bundle_delete',
  'user_bundles_set',
  'grant_set',
  'grant_revoke',
  'members_list',
  'invite_create',
  'invite_redeem',
  'invite_revoke',
  'member_revoke',
  'backup_snapshot',
])

export const POST = async (req: NextRequest) => {
  let token = req.cookies.get(cookie.access)?.value ?? ''
  const refresh = req.cookies.get(cookie.refresh)?.value ?? ''
  let refreshedTokens = null

  if ((!token || expiresIn(token) < 60) && refresh) {
    refreshedTokens = await requestTokens({
      grant_type: 'refresh_token',
      refresh_token: refresh,
    })
    if (refreshedTokens) {
      token = refreshedTokens.access_token
    }
  }

  if (!token) {
    return NextResponse.json({ error: 'Not signed in.' }, { status: 401 })
  }

  const { name, args } = (await req.json()) as { name?: string; args?: object }
  if (!name || !ALLOWED_TOOLS.has(name)) {
    return NextResponse.json({ error: `Unknown tool: ${name ?? ''}` }, { status: 400 })
  }

  try {
    const result = await callTool(token, name, args ?? {})
    const res = NextResponse.json({ result })
    if (refreshedTokens) setTokens(res, refreshedTokens)
    return res
  } catch (err) {
    if (err instanceof ToolError) {
      const res = NextResponse.json({ error: err.message }, { status: err.status })
      if (err.status === 401) clearTokens(res)
      return res
    }
    return NextResponse.json({ error: 'Unexpected hub error.' }, { status: 500 })
  }
}
