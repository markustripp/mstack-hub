import React, { useCallback, useMemo, useState } from 'react'
import {
  ArrowLeft,
  Check,
  Copy,
  ExternalLink,
  Globe,
  KeyRound,
  Lock,
  LogOut,
  Plus,
  RefreshCw,
  Search,
  Shield,
  Sparkles,
  Terminal,
  Trash2,
  UserPlus,
  Users,
  X,
} from 'lucide-react'
import type {
  AccessRequest,
  AppDetail,
  AppKind,
  AppSummary,
  Bundle,
  MembersResult,
  MySetupResult,
} from '@/types/hub'
import { mcpCall } from '@/api/client'
import { Checkbox } from './ui/checkbox'
import { Markdown } from './markdown'

const KIND_LABELS: Record<AppKind, string> = {
  mcp: 'MCP',
  webapp: 'Web-App',
  'claude-app': 'Claude-App',
  'external-mcp': 'External MCP',
}

function HealthBadge({ status }: { status: string }) {
  if (status === 'up') {
    return (
      <span className="inline-flex items-center gap-1.5 text-xs font-medium text-emerald-700 dark:text-emerald-400">
        <span className="h-2 w-2 rounded-full bg-emerald-500" />
        up
      </span>
    )
  }
  if (status === 'down') {
    return (
      <span className="inline-flex items-center gap-1.5 text-xs font-medium text-red-700 dark:text-red-400">
        <span className="h-2 w-2 rounded-full bg-red-500" />
        down
      </span>
    )
  }
  return (
    <span className="inline-flex items-center gap-1.5 text-xs text-zinc-400">
      <span className="h-2 w-2 rounded-full bg-zinc-300 dark:bg-zinc-700" />
      external
    </span>
  )
}

function CopyButton({ value, label = 'Copy' }: { value: string; label?: string }) {
  const [copied, setCopied] = useState(false)
  return (
    <button
      type="button"
      onClick={() => {
        navigator.clipboard?.writeText(value)
        setCopied(true)
        setTimeout(() => setCopied(false), 1800)
      }}
      className="inline-flex shrink-0 items-center gap-1.5 rounded-md border border-zinc-200 bg-white px-2.5 py-1 text-xs font-medium text-zinc-700 transition hover:bg-zinc-100 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-200 dark:hover:bg-zinc-800"
    >
      {copied ? <Check className="h-3.5 w-3.5 text-emerald-600" /> : <Copy className="h-3.5 w-3.5" />}
      {copied ? 'Copied' : label}
    </button>
  )
}

export function InviteOnboarding({
  initialToken = '',
  orgName,
  onRedeemed,
  onSignOut,
}: {
  initialToken?: string
  orgName: string
  onRedeemed: () => void
  onSignOut: () => void
}) {
  const [token, setToken] = useState(initialToken)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  const redeem = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!token.trim()) return
    setBusy(true)
    setError('')
    try {
      await mcpCall('invite_redeem', { token: token.trim() })
      onRedeemed()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Invite could not be redeemed.')
      setBusy(false)
    }
  }

  return (
    <div className="mx-auto flex min-h-screen max-w-md flex-col justify-center px-6">
      <div className="rounded-2xl border border-zinc-200 bg-white p-8 shadow-sm dark:border-zinc-800 dark:bg-zinc-900">
        <div className="mb-5 flex items-center gap-2.5">
          <div className="flex h-9 w-9 items-center justify-center rounded-lg bg-zinc-950 text-white dark:bg-white dark:text-zinc-950">
            <KeyRound className="h-4 w-4" />
          </div>
          <div>
            <h1 className="text-lg font-semibold">{orgName}</h1>
            <p className="text-xs text-zinc-500">Zero-PII One-Time Invite</p>
          </div>
        </div>
        <p className="mb-5 text-sm text-zinc-600 dark:text-zinc-400">
          You are signed in, but not yet a member of this Hub. Paste the one-time invite token from
          your Hub admin to unlock your starter bundles and apps.
        </p>
        <form onSubmit={redeem} className="space-y-4">
          <input
            type="text"
            value={token}
            onChange={(e) => setToken(e.target.value)}
            placeholder="Paste one-time invite token..."
            className="w-full rounded-lg border border-zinc-300 bg-white px-3 py-2 font-mono text-sm outline-none focus:border-zinc-900 dark:border-zinc-700 dark:bg-zinc-950 dark:focus:border-zinc-300"
            required
          />
          {error && (
            <p className="rounded-lg bg-red-50 px-3 py-2 text-xs text-red-700 dark:bg-red-950/40 dark:text-red-300">
              {error}
            </p>
          )}
          <div className="flex items-center justify-between gap-2">
            <button
              type="submit"
              disabled={busy}
              className="w-full rounded-lg bg-zinc-950 px-4 py-2 text-sm font-medium text-white transition hover:bg-zinc-800 disabled:opacity-50 dark:bg-white dark:text-zinc-950 dark:hover:bg-zinc-200"
            >
              {busy ? 'Joining…' : 'Join Hub'}
            </button>
          </div>
        </form>
        <div className="mt-4 text-center">
          <button
            type="button"
            onClick={onSignOut}
            className="text-xs text-zinc-500 hover:text-zinc-900 dark:hover:text-zinc-200"
          >
            Sign out
          </button>
        </div>
      </div>
    </div>
  )
}

export function HubApp({
  orgName,
  initialSetup,
  initialApps,
  onSignOut,
}: {
  orgName: string
  initialSetup: MySetupResult
  initialApps: AppSummary[]
  onSignOut: () => void
}) {
  const [setup, setSetup] = useState<MySetupResult>(initialSetup)
  const [apps, setApps] = useState<AppSummary[]>(initialApps)
  const [tab, setTab] = useState<'catalog' | 'setup' | 'access'>('catalog')
  const [kindFilter, setKindFilter] = useState<'all' | AppKind>('all')
  const [query, setQuery] = useState('')
  const [refreshing, setRefreshing] = useState(false)
  const [toast, setToast] = useState<string | null>(null)

  // Detail state
  const [selectedSlug, setSelectedSlug] = useState<string | null>(null)
  const [detail, setDetail] = useState<AppDetail | null>(null)
  const [loadingDetail, setLoadingDetail] = useState(false)

  // Access & Onboarding state
  const [requests, setRequests] = useState<AccessRequest[]>([])
  const [bundles, setBundles] = useState<Bundle[]>([])
  const [members, setMembers] = useState<MembersResult | null>(null)
  const [loadingAccess, setLoadingAccess] = useState(false)

  // Modals
  const [showCreatePrompt, setShowCreatePrompt] = useState(false)
  const [showInviteModal, setShowInviteModal] = useState(false)
  const [showRequestAccess, setShowRequestAccess] = useState(false)
  const [editingApp, setEditingApp] = useState<AppDetail['app'] | null>(null)

  const isAdmin = setup.hub_role === 'admin'

  const notify = useCallback((msg: string) => {
    setToast(msg)
    setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 3500)
  }, [])

  const refreshAll = useCallback(async () => {
    setRefreshing(true)
    try {
      const [nextSetup, nextApps] = await Promise.all([
        mcpCall<MySetupResult>('my_setup'),
        mcpCall<{ apps: AppSummary[] }>('apps_list'),
      ])
      setSetup(nextSetup)
      setApps(nextApps.apps)
    } catch (err) {
      notify(err instanceof Error ? err.message : 'Refresh failed')
    } finally {
      setRefreshing(false)
    }
  }, [notify])

  const openApp = useCallback(
    async (slug: string) => {
      setSelectedSlug(slug)
      setLoadingDetail(true)
      try {
        const res = await mcpCall<AppDetail>('app_get', { slug })
        setDetail(res)
      } catch (err) {
        notify(err instanceof Error ? err.message : 'Could not load app details')
        setSelectedSlug(null)
      } finally {
        setLoadingDetail(false)
      }
    },
    [notify],
  )

  const loadAccessTab = useCallback(async () => {
    setLoadingAccess(true)
    try {
      const [reqRes, bunRes, memRes] = await Promise.all([
        mcpCall<{ requests: AccessRequest[] }>('access_requests_list'),
        mcpCall<{ bundles: Bundle[] }>('bundles_list'),
        isAdmin ? mcpCall<MembersResult>('members_list') : Promise.resolve(null),
      ])
      setRequests(reqRes.requests)
      setBundles(bunRes.bundles)
      setMembers(memRes)
    } catch (err) {
      notify(err instanceof Error ? err.message : 'Could not load access data')
    } finally {
      setLoadingAccess(false)
    }
  }, [isAdmin, notify])

  const counts = useMemo(() => {
    const c: Record<'all' | AppKind, number> = {
      all: apps.length,
      mcp: 0,
      webapp: 0,
      'claude-app': 0,
      'external-mcp': 0,
    }
    for (const a of apps) c[a.kind] = (c[a.kind] ?? 0) + 1
    return c
  }, [apps])

  const filteredApps = useMemo(() => {
    const q = query.trim().toLowerCase()
    return apps.filter((a) => {
      if (kindFilter !== 'all' && a.kind !== kindFilter) return false
      if (!q) return true
      return (
        a.name.toLowerCase().includes(q) ||
        a.slug.toLowerCase().includes(q) ||
        a.tagline.toLowerCase().includes(q) ||
        a.tags.some((t) => t.toLowerCase().includes(q))
      )
    })
  }, [apps, kindFilter, query])

  const pendingRequestsCount = useMemo(
    () => requests.filter((r) => r.status === 'pending').length,
    [requests],
  )

  return (
    <div className="min-h-screen">
      {/* Top Bar */}
      <header className="sticky top-0 z-20 border-b border-zinc-200/80 bg-white/85 backdrop-blur dark:border-zinc-800/80 dark:bg-zinc-950/85">
        <div className="mx-auto flex max-w-5xl items-center justify-between gap-4 px-5 py-3.5">
          <div className="flex items-center gap-3">
            <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-zinc-950 font-mono text-sm font-bold text-white dark:bg-white dark:text-zinc-950">
              m
            </div>
            <div>
              <div className="flex items-center gap-2">
                <span className="text-base font-semibold tracking-tight">{orgName}</span>
                {setup.hub_role && (
                  <span className="rounded-full bg-zinc-100 px-2 py-0.5 text-[11px] font-medium text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300">
                    {setup.hub_role}
                  </span>
                )}
              </div>
              <p className="text-xs text-zinc-500">Internal App Store for AI &amp; MCP Services</p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void refreshAll()}
              disabled={refreshing}
              title="Refresh live data"
              className="inline-flex h-9 w-9 items-center justify-center rounded-lg border border-zinc-200 bg-white text-zinc-600 transition hover:bg-zinc-100 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
            >
              <RefreshCw className={`h-4 w-4 ${refreshing ? 'animate-spin' : ''}`} />
            </button>
            <button
              type="button"
              onClick={() => setShowCreatePrompt(true)}
              className="inline-flex h-9 items-center gap-1.5 rounded-lg bg-zinc-950 px-3.5 text-sm font-medium text-white transition hover:bg-zinc-800 dark:bg-white dark:text-zinc-950 dark:hover:bg-zinc-200"
            >
              <Plus className="h-4 w-4" />
              <span className="hidden sm:inline">New App</span>
            </button>
            <button
              type="button"
              onClick={onSignOut}
              title="Sign out"
              className="inline-flex h-9 w-9 items-center justify-center rounded-lg border border-zinc-200 bg-white text-zinc-600 transition hover:bg-zinc-100 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800"
            >
              <LogOut className="h-4 w-4" />
            </button>
          </div>
        </div>
      </header>

      <main className="mx-auto max-w-5xl px-5 py-6">
        {/* Tabs */}
        <div className="mb-6 flex flex-wrap items-center justify-between gap-3">
          <div className="inline-flex rounded-xl bg-zinc-200/70 p-1 dark:bg-zinc-900">
            {(
              [
                ['catalog', 'App Catalog'],
                ['setup', 'My Setup'],
                ['access', isAdmin ? 'Access & Onboarding' : 'Access Requests'],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                type="button"
                onClick={() => {
                  setTab(id)
                  setSelectedSlug(null)
                  setDetail(null)
                  if (id === 'access') void loadAccessTab()
                }}
                className={`rounded-lg px-3.5 py-1.5 text-sm font-medium transition ${
                  tab === id
                    ? 'bg-white text-zinc-950 shadow-xs dark:bg-zinc-800 dark:text-white'
                    : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-white'
                }`}
              >
                {label}
                {id === 'access' && pendingRequestsCount > 0 && (
                  <span className="ml-1.5 rounded-full bg-amber-500 px-1.5 py-0.5 text-[10px] font-semibold text-white">
                    {pendingRequestsCount}
                  </span>
                )}
              </button>
            ))}
          </div>

          {setup.bundles.length > 0 && (
            <div className="flex items-center gap-1.5 text-xs text-zinc-500">
              <span>Bundles:</span>
              {setup.bundles.map((b) => (
                <span
                  key={b}
                  className="rounded-md border border-zinc-200 bg-white px-2 py-0.5 font-mono text-[11px] text-zinc-700 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300"
                >
                  {b}
                </span>
              ))}
            </div>
          )}
        </div>

        {/* TAB 1: APP CATALOG */}
        {tab === 'catalog' && !selectedSlug && (
          <div className="space-y-4">
            <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
              <div className="flex flex-wrap gap-1.5">
                {(['all', 'mcp', 'webapp', 'claude-app', 'external-mcp'] as const).map((k) => (
                  <button
                    key={k}
                    type="button"
                    onClick={() => setKindFilter(k)}
                    className={`inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-xs font-medium transition ${
                      kindFilter === k
                        ? 'bg-zinc-950 text-white dark:bg-white dark:text-zinc-950'
                        : 'border border-zinc-200 bg-white text-zinc-700 hover:bg-zinc-100 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-300 dark:hover:bg-zinc-800'
                    }`}
                  >
                    {k === 'all' ? 'All' : KIND_LABELS[k]}
                    <span
                      className={`text-[11px] ${
                        kindFilter === k ? 'opacity-75' : 'text-zinc-400'
                      }`}
                    >
                      {counts[k]}
                    </span>
                  </button>
                ))}
              </div>

              <div className="relative w-full sm:w-64">
                <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-zinc-400" />
                <input
                  type="text"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder="Search apps, tags…"
                  className="w-full rounded-lg border border-zinc-200 bg-white py-1.5 pr-3 pl-9 text-sm outline-none focus:border-zinc-900 dark:border-zinc-800 dark:bg-zinc-900 dark:focus:border-zinc-400"
                />
              </div>
            </div>

            <div className="grid gap-3">
              {filteredApps.map((app) => (
                <button
                  key={app.slug}
                  type="button"
                  onClick={() => void openApp(app.slug)}
                  className="group w-full rounded-xl border border-zinc-200 bg-white p-5 text-left transition hover:border-zinc-400 hover:shadow-xs dark:border-zinc-800 dark:bg-zinc-900 dark:hover:border-zinc-600"
                >
                  <div className="flex items-start justify-between gap-4">
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <h2 className="text-base font-semibold text-zinc-950 group-hover:underline dark:text-zinc-50">
                          {app.name}
                        </h2>
                        {app.visibility === 'private' && (
                          <span className="inline-flex items-center gap-1 rounded-md bg-amber-100 px-2 py-0.5 text-[11px] font-medium text-amber-800 dark:bg-amber-950/60 dark:text-amber-300">
                            <Lock className="h-3 w-3" />
                            private · {app.status}
                          </span>
                        )}
                      </div>
                      {app.tagline && (
                        <p className="mt-1 text-sm text-zinc-600 dark:text-zinc-400">
                          {app.tagline}
                        </p>
                      )}
                    </div>
                    <HealthBadge status={app.health_status} />
                  </div>

                  <div className="mt-3.5 flex flex-wrap items-center gap-2">
                    <span className="rounded-md border border-zinc-200 bg-zinc-50 px-2 py-0.5 text-xs font-medium text-zinc-700 dark:border-zinc-800 dark:bg-zinc-950 dark:text-zinc-300">
                      {KIND_LABELS[app.kind]}
                    </span>
                    {app.my_role ? (
                      <span className="rounded-md bg-zinc-950 px-2 py-0.5 text-xs font-medium text-white dark:bg-zinc-100 dark:text-zinc-950">
                        Role: {app.my_role}
                      </span>
                    ) : app.visibility === 'private' ? (
                      <span className="rounded-md border border-zinc-200 px-2 py-0.5 text-xs text-zinc-600 dark:border-zinc-700 dark:text-zinc-400">
                        Owner draft
                      </span>
                    ) : (
                      <span className="rounded-md border border-dashed border-zinc-300 px-2 py-0.5 text-xs text-zinc-500 dark:border-zinc-700">
                        No access yet
                      </span>
                    )}
                    {app.tags.map((t) => (
                      <span key={t} className="text-xs text-zinc-400">
                        #{t}
                      </span>
                    ))}
                  </div>
                </button>
              ))}

              {filteredApps.length === 0 && (
                <div className="rounded-xl border border-dashed border-zinc-300 p-10 text-center text-sm text-zinc-500 dark:border-zinc-800">
                  No apps match this filter.
                </div>
              )}
            </div>
          </div>
        )}

        {/* APP DETAIL VIEW */}
        {tab === 'catalog' && selectedSlug && (
          <div className="space-y-5">
            <button
              type="button"
              onClick={() => {
                setSelectedSlug(null)
                setDetail(null)
              }}
              className="inline-flex items-center gap-1.5 text-sm text-zinc-500 hover:text-zinc-950 dark:hover:text-white"
            >
              <ArrowLeft className="h-4 w-4" />
              Back to Catalog
            </button>

            {loadingDetail || !detail ? (
              <div className="rounded-xl border border-zinc-200 bg-white p-10 text-center text-sm text-zinc-500 dark:border-zinc-800 dark:bg-zinc-900">
                Loading app details…
              </div>
            ) : (
              <div className="space-y-6 rounded-2xl border border-zinc-200 bg-white p-6 dark:border-zinc-800 dark:bg-zinc-900">
                <div className="flex flex-wrap items-start justify-between gap-4 border-b border-zinc-100 pb-5 dark:border-zinc-800">
                  <div>
                    <div className="mb-2 flex flex-wrap items-center gap-2">
                      <span className="rounded-md border border-zinc-200 bg-zinc-50 px-2 py-0.5 text-xs font-medium dark:border-zinc-800 dark:bg-zinc-950">
                        {KIND_LABELS[detail.app.kind]}
                      </span>
                      <span className="rounded-md border border-zinc-200 px-2 py-0.5 text-xs text-zinc-600 dark:border-zinc-800 dark:text-zinc-400">
                        {detail.app.status}
                      </span>
                      <span className="inline-flex items-center gap-1 rounded-md border border-zinc-200 px-2 py-0.5 text-xs text-zinc-600 dark:border-zinc-800 dark:text-zinc-400">
                        {detail.app.visibility === 'public' ? (
                          <Globe className="h-3 w-3" />
                        ) : (
                          <Lock className="h-3 w-3" />
                        )}
                        {detail.app.visibility}
                      </span>
                      <HealthBadge status={detail.app.health_status} />
                    </div>
                    <h1 className="text-2xl font-semibold tracking-tight">{detail.app.name}</h1>
                    {detail.app.tagline && (
                      <p className="mt-1 text-sm text-zinc-600 dark:text-zinc-400">
                        {detail.app.tagline}
                      </p>
                    )}
                    <div className="mt-2 flex flex-wrap items-center gap-4 text-xs text-zinc-500">
                      {detail.app.url && (
                        <a
                          href={detail.app.url}
                          target="_blank"
                          rel="noreferrer"
                          className="inline-flex items-center gap-1 font-medium text-zinc-900 underline decoration-zinc-300 underline-offset-4 hover:decoration-zinc-900 dark:text-zinc-100"
                        >
                          {detail.app.url}
                          <ExternalLink className="h-3 w-3" />
                        </a>
                      )}
                      {detail.app.repo_url && (
                        <a
                          href={detail.app.repo_url}
                          target="_blank"
                          rel="noreferrer"
                          className="inline-flex items-center gap-1 hover:text-zinc-900 dark:hover:text-zinc-100"
                        >
                          Repository
                          <ExternalLink className="h-3 w-3" />
                        </a>
                      )}
                    </div>
                  </div>

                  <div className="flex flex-wrap items-center gap-2">
                    {detail.app.visibility === 'public' && (
                      <button
                        type="button"
                        onClick={() => setShowRequestAccess(true)}
                        className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-200 bg-white px-3 py-1.5 text-xs font-medium text-zinc-700 hover:bg-zinc-100 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:bg-zinc-800"
                      >
                        <Shield className="h-3.5 w-3.5" />
                        {detail.app.has_access ? 'Request Higher Role' : 'Request Access'}
                      </button>
                    )}
                    {(isAdmin ||
                      (detail.app.visibility === 'private' &&
                        detail.app.owner_sub === setup.sub)) && (
                      <button
                        type="button"
                        onClick={() => setEditingApp(detail.app)}
                        className="rounded-lg border border-zinc-200 bg-white px-3 py-1.5 text-xs font-medium text-zinc-700 hover:bg-zinc-100 dark:border-zinc-700 dark:bg-zinc-950 dark:text-zinc-200 dark:hover:bg-zinc-800"
                      >
                        Edit
                      </button>
                    )}
                    {isAdmin && (
                      <button
                        type="button"
                        onClick={async () => {
                          const nextVis =
                            detail.app.visibility === 'public' ? 'private' : 'public'
                          if (
                            nextVis === 'public' &&
                            !window.confirm(
                              `Publish "${detail.app.name}" to the entire organization?\n\nReview check: Confirm its Better Auth roles / network restrictions are configured.`,
                            )
                          ) {
                            return
                          }
                          try {
                            await mcpCall('app_publish', {
                              slug: detail.app.slug,
                              visibility: nextVis,
                              status: nextVis === 'public' ? 'live' : detail.app.status,
                            })
                            notify(`Updated visibility to ${nextVis}`)
                            await Promise.all([openApp(detail.app.slug), refreshAll()])
                          } catch (err) {
                            notify(err instanceof Error ? err.message : 'Failed to publish')
                          }
                        }}
                        className="rounded-lg bg-zinc-950 px-3 py-1.5 text-xs font-medium text-white hover:bg-zinc-800 dark:bg-white dark:text-zinc-950"
                      >
                        {detail.app.visibility === 'public' ? 'Set Private' : 'Publish to Org'}
                      </button>
                    )}
                    {(isAdmin ||
                      (detail.app.visibility === 'private' &&
                        detail.app.owner_sub === setup.sub)) && (
                      <button
                        type="button"
                        onClick={async () => {
                          if (!window.confirm(`Delete "${detail.app.name}" permanently?`)) return
                          try {
                            await mcpCall('app_delete', { slug: detail.app.slug })
                            notify(`Deleted ${detail.app.slug}`)
                            setSelectedSlug(null)
                            setDetail(null)
                            await refreshAll()
                          } catch (err) {
                            notify(err instanceof Error ? err.message : 'Delete failed')
                          }
                        }}
                        className="inline-flex items-center gap-1 rounded-lg border border-red-200 px-2.5 py-1.5 text-xs font-medium text-red-700 hover:bg-red-50 dark:border-red-900 dark:text-red-400 dark:hover:bg-red-950/40"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                    )}
                  </div>
                </div>

                {/* Usage Guide */}
                <div>
                  <h2 className="mb-2 text-xs font-semibold tracking-wider text-zinc-500 uppercase">
                    Documentation
                  </h2>
                  <Markdown content={detail.app.usage_md} />
                </div>

                {/* Roles */}
                <div>
                  <h2 className="mb-2 text-xs font-semibold tracking-wider text-zinc-500 uppercase">
                    Roles
                  </h2>
                  <div className="flex flex-wrap items-center gap-2">
                    {detail.app.roles.map((r) => {
                      const active = detail.app.my_role === r
                      return (
                        <span
                          key={r}
                          className={`rounded-md px-2.5 py-1 text-xs font-medium ${
                            active
                              ? 'bg-zinc-950 text-white dark:bg-white dark:text-zinc-950'
                              : 'border border-zinc-200 bg-zinc-50 text-zinc-700 dark:border-zinc-800 dark:bg-zinc-950 dark:text-zinc-300'
                          }`}
                        >
                          {r}
                        </span>
                      )
                    })}
                    <span className="ml-1 text-xs text-zinc-500">
                      Your role: {detail.app.my_role ?? 'none'}
                    </span>
                  </div>
                </div>

                {/* MCP Install Commands */}
                {detail.install_commands && (
                  <div className="space-y-3">
                    <h2 className="text-xs font-semibold tracking-wider text-zinc-500 uppercase">
                      MCP Connection
                    </h2>
                    <div className="grid gap-2.5">
                      {(
                        [
                          ['Claude Code', detail.install_commands.claude_code],
                          ['Codex', detail.install_commands.codex],
                          ['OpenCode', detail.install_commands.opencode],
                          ['Claude Desktop', detail.install_commands.claude_desktop],
                        ] as const
                      ).map(([client, cmd]) => (
                        <div
                          key={client}
                          className="flex flex-col justify-between gap-2 rounded-xl border border-zinc-200 bg-zinc-50/70 p-3.5 sm:flex-row sm:items-center dark:border-zinc-800 dark:bg-zinc-950"
                        >
                          <div className="min-w-0">
                            <div className="text-[11px] font-semibold tracking-wider text-zinc-500 uppercase">
                              {client}
                            </div>
                            <code className="mt-1 block overflow-x-auto font-mono text-xs text-zinc-900 dark:text-zinc-100">
                              {cmd}
                            </code>
                          </div>
                          <CopyButton value={cmd} />
                        </div>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>
        )}

        {/* TAB 2: MY SETUP */}
        {tab === 'setup' && (
          <div className="space-y-5">
            <div className="rounded-2xl border border-zinc-200 bg-white p-6 dark:border-zinc-800 dark:bg-zinc-900">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <h2 className="text-lg font-semibold">Your Connected Apps</h2>
                  <p className="text-xs text-zinc-500">
                    Account ID: <code className="font-mono">{setup.sub}</code> · Hub role:{' '}
                    <span className="font-medium text-zinc-900 dark:text-zinc-100">
                      {setup.hub_role ?? 'none'}
                    </span>
                  </p>
                </div>
              </div>

              <div className="mt-5 space-y-3">
                {setup.accessible_apps.map((entry) => (
                  <div
                    key={entry.slug}
                    className="rounded-xl border border-zinc-200 p-4 dark:border-zinc-800"
                  >
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex items-center gap-2">
                        <span className="font-semibold">{entry.name}</span>
                        <span className="rounded bg-zinc-100 px-2 py-0.5 text-xs text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300">
                          {KIND_LABELS[entry.kind]}
                        </span>
                        {entry.role && (
                          <span className="rounded bg-zinc-950 px-2 py-0.5 text-xs text-white dark:bg-white dark:text-zinc-950">
                            {entry.role}
                          </span>
                        )}
                      </div>
                      {entry.url && (
                        <a
                          href={entry.url}
                          target="_blank"
                          rel="noreferrer"
                          className="inline-flex items-center gap-1 text-xs font-medium text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-white"
                        >
                          Open <ExternalLink className="h-3 w-3" />
                        </a>
                      )}
                    </div>
                    {entry.install_commands && (
                      <div className="mt-3 flex flex-wrap items-center justify-between gap-2 rounded-lg bg-zinc-50 px-3 py-2 dark:bg-zinc-950">
                        <code className="overflow-x-auto font-mono text-xs text-zinc-800 dark:text-zinc-200">
                          {entry.install_commands.claude_code}
                        </code>
                        <div className="flex items-center gap-1.5">
                          <CopyButton value={entry.install_commands.claude_code} label="Claude Code" />
                          <CopyButton value={entry.install_commands.codex} label="Codex" />
                          <CopyButton value={entry.install_commands.mcp_url} label="URL" />
                        </div>
                      </div>
                    )}
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}

        {/* TAB 3: ACCESS & ONBOARDING */}
        {tab === 'access' && (
          <div className="space-y-6">
            {loadingAccess ? (
              <div className="rounded-xl border border-zinc-200 bg-white p-10 text-center text-sm text-zinc-500 dark:border-zinc-800 dark:bg-zinc-900">
                Loading access data…
              </div>
            ) : (
              <>
                {/* Access Requests */}
                <section className="rounded-2xl border border-zinc-200 bg-white p-6 dark:border-zinc-800 dark:bg-zinc-900">
                  <div className="mb-4 flex items-center justify-between">
                    <h2 className="text-base font-semibold">Access Requests</h2>
                    <span className="text-xs text-zinc-500">{requests.length} total</span>
                  </div>
                  {requests.length === 0 ? (
                    <p className="text-sm text-zinc-500">No access requests yet.</p>
                  ) : (
                    <div className="space-y-2.5">
                      {requests.map((req) => (
                        <div
                          key={req.id}
                          className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-zinc-200 p-4 dark:border-zinc-800"
                        >
                          <div>
                            <div className="flex items-center gap-2">
                              <span className="font-medium">{req.app_slug}</span>
                              <span className="rounded bg-zinc-100 px-2 py-0.5 font-mono text-xs dark:bg-zinc-800">
                                {req.requested_role}
                              </span>
                              <span
                                className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${
                                  req.status === 'pending'
                                    ? 'bg-amber-100 text-amber-800 dark:bg-amber-950 dark:text-amber-300'
                                    : req.status === 'approved'
                                      ? 'bg-emerald-100 text-emerald-800 dark:bg-emerald-950 dark:text-emerald-300'
                                      : 'bg-red-100 text-red-800 dark:bg-red-950 dark:text-red-300'
                                }`}
                              >
                                {req.status}
                              </span>
                            </div>
                            <p className="mt-1 text-xs text-zinc-500">
                              {req.requester_label || req.sub}
                              {req.reason ? ` — “${req.reason}”` : ''}
                            </p>
                          </div>
                          {isAdmin && req.status === 'pending' && (
                            <div className="flex items-center gap-2">
                              <button
                                type="button"
                                onClick={async () => {
                                  await mcpCall('access_request_resolve', {
                                    request_id: req.id,
                                    decision: 'approve',
                                  })
                                  notify(`Approved ${req.app_slug}:${req.requested_role}`)
                                  await loadAccessTab()
                                }}
                                className="rounded-lg bg-zinc-950 px-3 py-1.5 text-xs font-medium text-white hover:bg-zinc-800 dark:bg-white dark:text-zinc-950"
                              >
                                Approve
                              </button>
                              <button
                                type="button"
                                onClick={async () => {
                                  await mcpCall('access_request_resolve', {
                                    request_id: req.id,
                                    decision: 'deny',
                                  })
                                  notify('Request denied')
                                  await loadAccessTab()
                                }}
                                className="rounded-lg border border-zinc-200 px-3 py-1.5 text-xs font-medium text-zinc-700 hover:bg-zinc-100 dark:border-zinc-700 dark:text-zinc-300"
                              >
                                Deny
                              </button>
                            </div>
                          )}
                        </div>
                      ))}
                    </div>
                  )}
                </section>

                {/* Role Bundles */}
                <section className="rounded-2xl border border-zinc-200 bg-white p-6 dark:border-zinc-800 dark:bg-zinc-900">
                  <div className="mb-4 flex items-center justify-between">
                    <h2 className="text-base font-semibold">Role Bundles</h2>
                    <span className="text-xs text-zinc-500">{bundles.length} bundles</span>
                  </div>
                  <div className="grid gap-3 sm:grid-cols-2">
                    {bundles.map((b) => (
                      <div
                        key={b.slug}
                        className="rounded-xl border border-zinc-200 p-4 dark:border-zinc-800"
                      >
                        <div className="flex items-center justify-between">
                          <h3 className="font-semibold">{b.name}</h3>
                          <code className="text-xs text-zinc-400">{b.slug}</code>
                        </div>
                        {b.description && (
                          <p className="mt-1 text-xs text-zinc-500">{b.description}</p>
                        )}
                        <div className="mt-3 flex flex-wrap gap-1.5">
                          {b.apps.map((m) => (
                            <span
                              key={`${m.app_slug}:${m.role}`}
                              className="rounded-md bg-zinc-100 px-2 py-0.5 font-mono text-[11px] text-zinc-800 dark:bg-zinc-800 dark:text-zinc-200"
                            >
                              {m.app_slug}:{m.role}
                            </span>
                          ))}
                        </div>
                      </div>
                    ))}
                  </div>
                </section>

                {/* Admin: Members & Zero-PII Invites */}
                {isAdmin && members && (
                  <section className="rounded-2xl border border-zinc-200 bg-white p-6 dark:border-zinc-800 dark:bg-zinc-900">
                    <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
                      <div className="flex items-center gap-2">
                        <Users className="h-4 w-4 text-zinc-500" />
                        <h2 className="text-base font-semibold">Members &amp; Zero-PII Invites</h2>
                      </div>
                      <button
                        type="button"
                        onClick={() => setShowInviteModal(true)}
                        className="inline-flex items-center gap-1.5 rounded-lg bg-zinc-950 px-3 py-1.5 text-xs font-medium text-white hover:bg-zinc-800 dark:bg-white dark:text-zinc-950"
                      >
                        <UserPlus className="h-3.5 w-3.5" />
                        Create Invite
                      </button>
                    </div>

                    <div className="space-y-4">
                      <div>
                        <h3 className="mb-2 text-xs font-semibold tracking-wider text-zinc-500 uppercase">
                          Members ({members.members.length})
                        </h3>
                        <div className="divide-y divide-zinc-100 rounded-xl border border-zinc-200 dark:divide-zinc-800 dark:border-zinc-800">
                          {members.members.map((m) => (
                            <div
                              key={`${m.iss}:${m.sub}`}
                              className="flex flex-wrap items-center justify-between gap-2 px-4 py-3 text-sm"
                            >
                              <div>
                                <span className="font-medium">{m.label || 'Unnamed member'}</span>
                                <code className="ml-2 text-xs text-zinc-400">{m.sub}</code>
                              </div>
                              <div className="flex items-center gap-2">
                                <span className="rounded bg-zinc-100 px-2 py-0.5 text-xs font-medium dark:bg-zinc-800">
                                  {m.role}
                                </span>
                                {m.sub !== setup.sub && (
                                  <button
                                    type="button"
                                    onClick={async () => {
                                      if (!window.confirm(`Revoke access for ${m.label || m.sub}?`))
                                        return
                                      try {
                                        await mcpCall('member_revoke', { iss: m.iss, sub: m.sub })
                                        notify('Member revoked')
                                        await loadAccessTab()
                                      } catch (err) {
                                        notify(
                                          err instanceof Error ? err.message : 'Revoke failed',
                                        )
                                      }
                                    }}
                                    className="text-xs text-red-600 hover:underline dark:text-red-400"
                                  >
                                    Revoke
                                  </button>
                                )}
                              </div>
                            </div>
                          ))}
                        </div>
                      </div>

                      <div>
                        <h3 className="mb-2 text-xs font-semibold tracking-wider text-zinc-500 uppercase">
                          Open One-Time Invites ({members.invites.length})
                        </h3>
                        {members.invites.length === 0 ? (
                          <p className="text-xs text-zinc-500">No pending invites.</p>
                        ) : (
                          <div className="divide-y divide-zinc-100 rounded-xl border border-zinc-200 dark:divide-zinc-800 dark:border-zinc-800">
                            {members.invites.map((inv) => (
                              <div
                                key={inv.id}
                                className="flex flex-wrap items-center justify-between gap-2 px-4 py-3 text-sm"
                              >
                                <div>
                                  <span className="font-medium">{inv.label || 'Invite'}</span>
                                  <span className="ml-2 rounded bg-zinc-100 px-2 py-0.5 text-xs dark:bg-zinc-800">
                                    {inv.role}
                                  </span>
                                  <span className="ml-2 text-xs text-zinc-400">
                                    expires {new Date(inv.expires_at).toLocaleString()}
                                  </span>
                                </div>
                                <button
                                  type="button"
                                  onClick={async () => {
                                    try {
                                      await mcpCall('invite_revoke', { id: inv.id })
                                      notify('Invite revoked')
                                      await loadAccessTab()
                                    } catch (err) {
                                      notify(
                                        err instanceof Error ? err.message : 'Could not revoke invite',
                                      )
                                    }
                                  }}
                                  className="text-xs font-medium text-red-600 hover:underline dark:text-red-400"
                                >
                                  Revoke
                                </button>
                              </div>
                            ))}
                          </div>
                        )}
                      </div>
                    </div>
                  </section>
                )}
              </>
            )}
          </div>
        )}
      </main>

      {/* MODALS */}
      {showCreatePrompt && (
        <CreateAppPromptModal
          onClose={() => setShowCreatePrompt(false)}
          onCreated={async () => {
            await refreshAll()
          }}
        />
      )}

      {showInviteModal && (
        <CreateInviteModal
          bundles={bundles}
          onClose={() => setShowInviteModal(false)}
          onCreated={async () => {
            await loadAccessTab()
          }}
        />
      )}

      {showRequestAccess && detail && (
        <RequestAccessModal
          app={detail.app}
          onClose={() => setShowRequestAccess(false)}
          onSubmitted={() => {
            notify('Access request sent to Hub admins')
            setShowRequestAccess(false)
          }}
        />
      )}

      {editingApp && (
        <EditAppModal
          app={editingApp}
          onClose={() => setEditingApp(null)}
          onSaved={async () => {
            const slug = editingApp.slug
            setEditingApp(null)
            notify(`Saved ${slug}`)
            await Promise.all([openApp(slug), refreshAll()])
          }}
        />
      )}

      {toast && (
        <div className="fixed right-5 bottom-5 z-50 rounded-xl bg-zinc-950 px-4 py-2.5 text-sm font-medium text-white shadow-lg dark:bg-white dark:text-zinc-950">
          {toast}
        </div>
      )}
    </div>
  )
}

function ModalShell({
  title,
  onClose,
  children,
}: {
  title: string
  onClose: () => void
  children: React.ReactNode
}) {
  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-black/50 p-4 backdrop-blur-xs">
      <div className="max-h-[90vh] w-full max-w-xl overflow-y-auto rounded-2xl border border-zinc-200 bg-white p-6 shadow-xl dark:border-zinc-800 dark:bg-zinc-900">
        <div className="mb-4 flex items-center justify-between">
          <h2 className="text-lg font-semibold">{title}</h2>
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg p-1 text-zinc-400 hover:bg-zinc-100 hover:text-zinc-900 dark:hover:bg-zinc-800 dark:hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
        {children}
      </div>
    </div>
  )
}

function CreateAppPromptModal({
  onClose,
  onCreated,
}: {
  onClose: () => void
  onCreated: () => Promise<void>
}) {
  const [components, setComponents] = useState<Array<'mcp' | 'internal-app' | 'website'>>([
    'mcp',
    'internal-app',
  ])
  const [name, setName] = useState('')
  const [description, setDescription] = useState('')
  const [registerDraft, setRegisterDraft] = useState(true)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [result, setResult] = useState<{
    slug: string
    prompt: string
    registered_draft: boolean
  } | null>(null)

  const toggleComponent = (c: 'mcp' | 'internal-app' | 'website') => {
    setComponents((cur) => {
      if (cur.includes(c)) {
        if (cur.length === 1) return cur
        return cur.filter((x) => x !== c)
      }
      return [...cur, c]
    })
  }

  const primaryKind = components.includes('mcp') ? 'mcp' : 'webapp'

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError('')
    try {
      const res = await mcpCall<{ slug: string; prompt: string; registered_draft: boolean }>(
        'create_app_prompt',
        { kind: primaryKind, components, name, description, register_draft: registerDraft },
      )
      setResult(res)
      if (res.registered_draft) await onCreated()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to create prompt')
    } finally {
      setBusy(false)
    }
  }

  return (
    <ModalShell title="Create New App" onClose={onClose}>
      {result ? (
        <div className="space-y-4">
          <div className="flex items-center justify-between">
            <span className="inline-flex items-center gap-1.5 text-sm font-medium text-emerald-700 dark:text-emerald-400">
              <Sparkles className="h-4 w-4" />
              {result.registered_draft
                ? `Private draft "${result.slug}" registered`
                : `Starter prompt ready`}
            </span>
            <CopyButton value={result.prompt} label="Copy Prompt" />
          </div>
          <pre className="max-h-72 overflow-y-auto rounded-xl border border-zinc-200 bg-zinc-50 p-3.5 font-mono text-xs whitespace-pre-wrap text-zinc-800 dark:border-zinc-800 dark:bg-zinc-950 dark:text-zinc-200">
            {result.prompt}
          </pre>
          <p className="text-xs text-zinc-500">
            Paste this prompt into Claude Code, Codex, or OpenCode. It starts as a private draft
            with owner-only access guidance until a Hub admin publishes it to the organization.
          </p>
          <div className="flex justify-end">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg bg-zinc-950 px-4 py-2 text-sm font-medium text-white dark:bg-white dark:text-zinc-950"
            >
              Done
            </button>
          </div>
        </div>
      ) : (
        <form onSubmit={submit} className="space-y-4">
          <div>
            <div className="mb-1.5 flex items-center justify-between">
              <label className="text-xs font-medium text-zinc-600 dark:text-zinc-400">
                Components
              </label>
              <span className="text-[11px] text-zinc-400">Multi-select supported</span>
            </div>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
              {(
                [
                  ['mcp', 'MCP Service', 'Rust, Turso'],
                  ['internal-app', 'Internal App', 'Vite, shadcn/ui'],
                  ['website', 'Website / E-Commerce', 'Next.js, SEO'],
                ] as const
              ).map(([k, title, subtitle]) => {
                const active = components.includes(k)
                return (
                  <button
                    key={k}
                    type="button"
                    onClick={() => toggleComponent(k)}
                    className={`flex flex-col items-start gap-0.5 rounded-lg border px-3 py-2.5 text-left transition ${
                      active
                        ? 'border-zinc-950 bg-zinc-950 text-white dark:border-white dark:bg-white dark:text-zinc-950'
                        : 'border-zinc-200 text-zinc-700 hover:bg-zinc-50 dark:border-zinc-800 dark:text-zinc-300 dark:hover:bg-zinc-800'
                    }`}
                  >
                    <span className="inline-flex w-full items-center justify-between gap-1.5 text-xs font-medium">
                      <span>{title}</span>
                      {active && <Check className="h-3.5 w-3.5 shrink-0" />}
                    </span>
                    <span
                      className={`text-[11px] ${
                        active
                          ? 'text-zinc-300 dark:text-zinc-600'
                          : 'text-zinc-500 dark:text-zinc-400'
                      }`}
                    >
                      {subtitle}
                    </span>
                  </button>
                )
              })}
            </div>
          </div>

          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-600 dark:text-zinc-400">
              App Name
            </label>
            <input
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Inventory Watch"
              required
              className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-2 text-sm outline-none focus:border-zinc-900 dark:border-zinc-800 dark:bg-zinc-950"
            />
          </div>

          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-600 dark:text-zinc-400">
              What should it do?
            </label>
            <textarea
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              rows={3}
              required
              placeholder="Tracks warehouse stock across Salzburg & Vienna with low-stock alerts…"
              className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-2 text-sm outline-none focus:border-zinc-900 dark:border-zinc-800 dark:bg-zinc-950"
            />
          </div>

          <label
            htmlFor="register-draft"
            className="flex cursor-pointer items-center gap-2.5 text-xs text-zinc-600 select-none dark:text-zinc-400"
          >
            <Checkbox
              id="register-draft"
              checked={registerDraft}
              onCheckedChange={(checked) => setRegisterDraft(checked === true)}
            />
            <span>
              Reserve private draft in the catalog right away (visible only to you &amp; Hub admins)
            </span>
          </label>

          {error && <p className="text-xs text-red-600">{error}</p>}

          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-zinc-200 px-3.5 py-2 text-sm text-zinc-700 dark:border-zinc-800 dark:text-zinc-300"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={busy}
              className="inline-flex items-center gap-1.5 rounded-lg bg-zinc-950 px-4 py-2 text-sm font-medium text-white disabled:opacity-50 dark:bg-white dark:text-zinc-950"
            >
              <Terminal className="h-4 w-4" />
              {busy ? 'Generating…' : 'Generate Starter Prompt'}
            </button>
          </div>
        </form>
      )}
    </ModalShell>
  )
}

function CreateInviteModal({
  bundles,
  onClose,
  onCreated,
}: {
  bundles: Bundle[]
  onClose: () => void
  onCreated: () => Promise<void>
}) {
  const [role, setRole] = useState<'editor' | 'admin'>('editor')
  const [label, setLabel] = useState('')
  const [selectedBundles, setSelectedBundles] = useState<string[]>([])
  const [busy, setBusy] = useState(false)
  const [created, setCreated] = useState<{ token: string; inviteLink: string } | null>(null)
  const [error, setError] = useState('')

  const toggleBundle = (slug: string) => {
    setSelectedBundles((cur) =>
      cur.includes(slug) ? cur.filter((x) => x !== slug) : [...cur, slug],
    )
  }

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError('')
    try {
      const res = await mcpCall<{ token: string }>('invite_create', {
        role,
        label,
        bundles: selectedBundles,
      })
      const inviteLink = `${window.location.origin}/?invite=${encodeURIComponent(res.token)}`
      setCreated({ token: res.token, inviteLink })
      await onCreated()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to create invite')
    } finally {
      setBusy(false)
    }
  }

  return (
    <ModalShell title="Create Zero-PII One-Time Invite" onClose={onClose}>
      {created ? (
        <div className="space-y-4">
          <p className="text-sm text-zinc-600 dark:text-zinc-400">
            This token is shown <strong>once</strong> (only its SHA-256 hash is stored). Send the
            invite link out-of-band to your teammate:
          </p>
          <div className="space-y-2">
            <div className="flex items-center justify-between gap-2 rounded-xl border border-zinc-200 bg-zinc-50 p-3 dark:border-zinc-800 dark:bg-zinc-950">
              <code className="overflow-x-auto font-mono text-xs">{created.inviteLink}</code>
              <CopyButton value={created.inviteLink} label="Copy Link" />
            </div>
            <div className="flex items-center justify-between gap-2 rounded-xl border border-zinc-200 bg-zinc-50 p-3 dark:border-zinc-800 dark:bg-zinc-950">
              <code className="overflow-x-auto font-mono text-xs">{created.token}</code>
              <CopyButton value={created.token} label="Copy Token" />
            </div>
          </div>
          <div className="flex justify-end">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg bg-zinc-950 px-4 py-2 text-sm font-medium text-white dark:bg-white dark:text-zinc-950"
            >
              Done
            </button>
          </div>
        </div>
      ) : (
        <form onSubmit={submit} className="space-y-4">
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-600 dark:text-zinc-400">
              Non-PII Label (optional)
            </label>
            <input
              type="text"
              value={label}
              onChange={(e) => setLabel(e.target.value)}
              placeholder="e.g. Anna · Marketing"
              className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-2 text-sm outline-none focus:border-zinc-900 dark:border-zinc-800 dark:bg-zinc-950"
            />
          </div>

          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-600 dark:text-zinc-400">
              Hub Role
            </label>
            <div className="grid grid-cols-2 gap-2">
              {(['editor', 'admin'] as const).map((r) => (
                <button
                  key={r}
                  type="button"
                  onClick={() => setRole(r)}
                  className={`rounded-lg border px-3 py-2 text-xs font-medium ${
                    role === r
                      ? 'border-zinc-950 bg-zinc-950 text-white dark:border-white dark:bg-white dark:text-zinc-950'
                      : 'border-zinc-200 text-zinc-700 dark:border-zinc-800 dark:text-zinc-300'
                  }`}
                >
                  {r === 'editor' ? 'Member (editor)' : 'Hub Admin'}
                </button>
              ))}
            </div>
          </div>

          {bundles.length > 0 && (
            <div>
              <label className="mb-1.5 block text-xs font-medium text-zinc-600 dark:text-zinc-400">
                Starter Bundles
              </label>
              <div className="flex flex-wrap gap-2">
                {bundles.map((b) => {
                  const active = selectedBundles.includes(b.slug)
                  return (
                    <button
                      key={b.slug}
                      type="button"
                      onClick={() => toggleBundle(b.slug)}
                      className={`rounded-lg border px-3 py-1.5 text-xs font-medium ${
                        active
                          ? 'border-zinc-950 bg-zinc-950 text-white dark:border-white dark:bg-white dark:text-zinc-950'
                          : 'border-zinc-200 text-zinc-700 dark:border-zinc-800 dark:text-zinc-300'
                      }`}
                    >
                      {b.name}
                    </button>
                  )
                })}
              </div>
            </div>
          )}

          {error && <p className="text-xs text-red-600">{error}</p>}

          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border border-zinc-200 px-3.5 py-2 text-sm text-zinc-700 dark:border-zinc-800 dark:text-zinc-300"
            >
              Cancel
            </button>
            <button
              type="submit"
              disabled={busy}
              className="rounded-lg bg-zinc-950 px-4 py-2 text-sm font-medium text-white disabled:opacity-50 dark:bg-white dark:text-zinc-950"
            >
              {busy ? 'Creating…' : 'Create One-Time Invite'}
            </button>
          </div>
        </form>
      )}
    </ModalShell>
  )
}

function RequestAccessModal({
  app,
  onClose,
  onSubmitted,
}: {
  app: AppDetail['app']
  onClose: () => void
  onSubmitted: () => void
}) {
  const [role, setRole] = useState(app.roles[0] ?? 'viewer')
  const [reason, setReason] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError('')
    try {
      await mcpCall('access_request_create', {
        app_slug: app.slug,
        requested_role: role,
        reason,
      })
      onSubmitted()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Request failed')
      setBusy(false)
    }
  }

  return (
    <ModalShell title={`Request Access · ${app.name}`} onClose={onClose}>
      <form onSubmit={submit} className="space-y-4">
        <div>
          <label className="mb-1 block text-xs font-medium text-zinc-600 dark:text-zinc-400">
            Role
          </label>
          <select
            value={role}
            onChange={(e) => setRole(e.target.value)}
            className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-2 text-sm dark:border-zinc-800 dark:bg-zinc-950"
          >
            {(app.roles.length > 0 ? app.roles : ['viewer', 'editor', 'admin']).map((r) => (
              <option key={r} value={r}>
                {r}
              </option>
            ))}
          </select>
        </div>
        <div>
          <label className="mb-1 block text-xs font-medium text-zinc-600 dark:text-zinc-400">
            Reason
          </label>
          <textarea
            value={reason}
            onChange={(e) => setReason(e.target.value)}
            rows={3}
            placeholder="Brief context for Hub admins…"
            className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-2 text-sm dark:border-zinc-800 dark:bg-zinc-950"
          />
        </div>
        {error && <p className="text-xs text-red-600">{error}</p>}
        <div className="flex justify-end gap-2">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-zinc-200 px-3.5 py-2 text-sm text-zinc-700 dark:border-zinc-800 dark:text-zinc-300"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={busy}
            className="rounded-lg bg-zinc-950 px-4 py-2 text-sm font-medium text-white disabled:opacity-50 dark:bg-white dark:text-zinc-950"
          >
            {busy ? 'Sending…' : 'Send Request'}
          </button>
        </div>
      </form>
    </ModalShell>
  )
}

function EditAppModal({
  app,
  onClose,
  onSaved,
}: {
  app: AppDetail['app']
  onClose: () => void
  onSaved: () => Promise<void>
}) {
  const [name, setName] = useState(app.name)
  const [tagline, setTagline] = useState(app.tagline)
  const [url, setUrl] = useState(app.url)
  const [healthUrl, setHealthUrl] = useState(app.health_url)
  const [mcpResource, setMcpResource] = useState(app.mcp_resource)
  const [repoUrl, setRepoUrl] = useState(app.repo_url)
  const [roles, setRoles] = useState(app.roles.join(', '))
  const [tags, setTags] = useState(app.tags.join(', '))
  const [usageMd, setUsageMd] = useState(app.usage_md)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError('')
    try {
      await mcpCall('app_upsert', {
        slug: app.slug,
        name,
        tagline,
        kind: app.kind,
        url,
        health_url: healthUrl,
        mcp_resource: mcpResource,
        repo_url: repoUrl,
        usage_md: usageMd,
        roles: roles
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean),
        tags: tags
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean),
      })
      await onSaved()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Save failed')
      setBusy(false)
    }
  }

  return (
    <ModalShell title={`Edit · ${app.slug}`} onClose={onClose}>
      <form onSubmit={submit} className="space-y-3">
        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-500">Name</label>
            <input
              value={name}
              onChange={(e) => setName(e.target.value)}
              required
              className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-1.5 text-sm dark:border-zinc-800 dark:bg-zinc-950"
            />
          </div>
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-500">Tagline</label>
            <input
              value={tagline}
              onChange={(e) => setTagline(e.target.value)}
              className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-1.5 text-sm dark:border-zinc-800 dark:bg-zinc-950"
            />
          </div>
        </div>
        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-500">App URL</label>
            <input
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-1.5 font-mono text-xs dark:border-zinc-800 dark:bg-zinc-950"
            />
          </div>
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-500">Health URL</label>
            <input
              value={healthUrl}
              onChange={(e) => setHealthUrl(e.target.value)}
              className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-1.5 font-mono text-xs dark:border-zinc-800 dark:bg-zinc-950"
            />
          </div>
        </div>
        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-500">MCP Resource URL</label>
            <input
              value={mcpResource}
              onChange={(e) => setMcpResource(e.target.value)}
              className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-1.5 font-mono text-xs dark:border-zinc-800 dark:bg-zinc-950"
            />
          </div>
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-500">Repository URL</label>
            <input
              value={repoUrl}
              onChange={(e) => setRepoUrl(e.target.value)}
              className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-1.5 font-mono text-xs dark:border-zinc-800 dark:bg-zinc-950"
            />
          </div>
        </div>
        <div className="grid gap-3 sm:grid-cols-2">
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-500">
              Roles (lowest → highest, comma-separated)
            </label>
            <input
              value={roles}
              onChange={(e) => setRoles(e.target.value)}
              className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-1.5 font-mono text-xs dark:border-zinc-800 dark:bg-zinc-950"
            />
          </div>
          <div>
            <label className="mb-1 block text-xs font-medium text-zinc-500">
              Tags (comma-separated)
            </label>
            <input
              value={tags}
              onChange={(e) => setTags(e.target.value)}
              className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-1.5 font-mono text-xs dark:border-zinc-800 dark:bg-zinc-950"
            />
          </div>
        </div>
        <div>
          <label className="mb-1 block text-xs font-medium text-zinc-500">
            Usage &amp; Auth Guide (Markdown)
          </label>
          <textarea
            value={usageMd}
            onChange={(e) => setUsageMd(e.target.value)}
            rows={6}
            className="w-full rounded-lg border border-zinc-200 bg-white px-3 py-2 font-mono text-xs dark:border-zinc-800 dark:bg-zinc-950"
          />
        </div>
        {error && <p className="text-xs text-red-600">{error}</p>}
        <div className="flex justify-end gap-2 pt-1">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-zinc-200 px-3.5 py-2 text-sm text-zinc-700 dark:border-zinc-800 dark:text-zinc-300"
          >
            Cancel
          </button>
          <button
            type="submit"
            disabled={busy}
            className="rounded-lg bg-zinc-950 px-4 py-2 text-sm font-medium text-white disabled:opacity-50 dark:bg-white dark:text-zinc-950"
          >
            {busy ? 'Saving…' : 'Save Changes'}
          </button>
        </div>
      </form>
    </ModalShell>
  )
}
