import { cookies } from 'next/headers'
import Link from 'next/link'
import { ShieldCheck } from 'lucide-react'

import { HubApp, InviteOnboarding } from '@/components/hub-app'
import {
  callTool,
  cookie,
  expiresIn,
  orgName,
  requestTokens,
  ToolError,
  type AppSummary,
  type MySetupResult,
} from '@/lib/hub'

export const dynamic = 'force-dynamic'

export default async function HomePage({
  searchParams,
}: {
  searchParams: Promise<{ invite?: string }>
}) {
  const { invite } = await searchParams
  const jar = await cookies()
  let token = jar.get(cookie.access)?.value ?? ''
  const refresh = jar.get(cookie.refresh)?.value ?? ''

  if ((!token || expiresIn(token) < 60) && refresh) {
    const refreshed = await requestTokens({
      grant_type: 'refresh_token',
      refresh_token: refresh,
    })
    if (refreshed) {
      token = refreshed.access_token
    }
  }

  if (!token) {
    const returnTo = invite ? `/?invite=${encodeURIComponent(invite)}` : '/'
    return (
      <div className="mx-auto flex min-h-screen max-w-md flex-col justify-center px-6">
        <div className="rounded-2xl border border-zinc-200 bg-white p-8 shadow-sm dark:border-zinc-800 dark:bg-zinc-900">
          <div className="mb-6 flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-zinc-950 font-mono text-base font-bold text-white dark:bg-white dark:text-zinc-950">
              m
            </div>
            <div>
              <h1 className="text-lg font-semibold tracking-tight">{orgName}</h1>
              <p className="text-xs text-zinc-500">Internal App Store for AI &amp; MCP Services</p>
            </div>
          </div>

          <p className="mb-6 text-sm leading-relaxed text-zinc-600 dark:text-zinc-400">
            Sign in with your company account to browse approved MCP services, web apps, and SaaS
            connectors, copy client setups, or request access.
          </p>

          <Link
            href={`/auth/login?returnTo=${encodeURIComponent(returnTo)}`}
            className="flex w-full items-center justify-center gap-2 rounded-xl bg-zinc-950 px-4 py-2.5 text-sm font-medium text-white transition hover:bg-zinc-800 dark:bg-white dark:text-zinc-950 dark:hover:bg-zinc-200"
          >
            <ShieldCheck className="h-4 w-4" />
            Sign in with Company Auth
          </Link>

          <p className="mt-5 text-center text-[11px] text-zinc-400">
            OAuth 2.1 + PKCE · Zero-PII (<code className="font-mono">sub</code>-only)
          </p>
        </div>
      </div>
    )
  }

  let setup: MySetupResult | null = null
  let apps: AppSummary[] = []
  let authStatus: 'ok' | 'expired' | 'needs_invite' = 'ok'

  try {
    const [s, a] = await Promise.all([
      callTool<MySetupResult>(token, 'my_setup'),
      callTool<{ apps: AppSummary[] }>(token, 'apps_list'),
    ])
    setup = s
    apps = a.apps
  } catch (err) {
    if (err instanceof ToolError) {
      authStatus = err.status === 401 ? 'expired' : 'needs_invite'
    } else {
      throw err
    }
  }

  if (authStatus === 'expired') {
    return (
      <div className="mx-auto flex min-h-screen max-w-md flex-col justify-center px-6 text-center">
        <div className="rounded-2xl border border-zinc-200 bg-white p-8 dark:border-zinc-800 dark:bg-zinc-900">
          <p className="mb-4 text-sm text-zinc-600 dark:text-zinc-400">
            Your session has expired. Please sign in again.
          </p>
          <Link
            href="/auth/login"
            className="inline-flex rounded-xl bg-zinc-950 px-4 py-2 text-sm font-medium text-white dark:bg-white dark:text-zinc-950"
          >
            Sign in
          </Link>
        </div>
      </div>
    )
  }

  if (authStatus === 'needs_invite' || !setup) {
    return <InviteOnboarding initialToken={invite ?? ''} orgName={orgName} />
  }

  return <HubApp orgName={orgName} initialSetup={setup} initialApps={apps} />
}
