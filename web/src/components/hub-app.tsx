import React, { useCallback, useMemo, useState } from 'react'
import { Bell, KeyRound, LogOut, Plus, RefreshCw, Shield, User } from 'lucide-react'
import { mcpCall } from '@/api/client'
import { resolveLogoSrc } from '@/config'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { Input } from '@/components/ui/input'
import type {
  AccessRequest,
  AppDetail,
  AppRecord,
  AppSummary,
  Bundle,
  HubConfig,
  MembersResult,
  MySetupResult,
} from '@/types/hub'
import { AccessView, type StaleAppItem } from './access-view'
import { CreateInviteDialog, EditAppDialog, RequestAccessDialog, TransferDialog } from './action-dialogs'
import { AppDetailView } from './app-detail-view'
import { CatalogView } from './catalog-view'
import { CreateAppView } from './create-app-view'
import { HomeView } from './home-view'
import { MySetupView } from './my-setup-view'

type PageId = 'home' | 'catalog' | 'setup' | 'notifications' | 'create'

function loadPinnedSlugs(user: MySetupResult, apps: AppSummary[]): string[] {
  const key = `mstack-hub:pinned:${user.iss}:${user.sub}`
  try {
    const raw = window.localStorage.getItem(key)
    if (raw) {
      const parsed = JSON.parse(raw)
      if (Array.isArray(parsed)) return parsed.filter((x): x is string => typeof x === 'string')
    }
  } catch {
    // ignore storage errors
  }
  return apps
    .filter((a) => a.has_access && a.visibility === 'public' && a.status === 'live')
    .slice(0, 4)
    .map((a) => a.slug)
}

export function InviteOnboarding({
  initialToken,
  orgName,
  onRedeemed,
  onSignOut,
}: {
  initialToken: string
  orgName: string
  onRedeemed: () => void
  onSignOut: () => void
}) {
  const [token, setToken] = useState(initialToken)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  const redeem = async (e: React.FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError('')
    try {
      await mcpCall('invite_redeem', { token: token.trim() })
      onRedeemed()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Invite could not be redeemed.')
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="mx-auto flex min-h-screen max-w-md flex-col justify-center px-6">
      <Card>
        <CardHeader>
          <div className="mb-2 flex size-10 items-center justify-center rounded-xl bg-primary text-primary-foreground">
            <KeyRound className="size-5" />
          </div>
          <CardTitle>Join {orgName}</CardTitle>
          <CardDescription>
            Paste your one-time invite token from your Hub admin. Only your anonymous account ID is
            stored, never your email or name.
          </CardDescription>
        </CardHeader>
        <CardContent>
          <form onSubmit={redeem} className="space-y-4">
            <Input
              type="text"
              value={token}
              onChange={(e) => setToken(e.target.value)}
              placeholder="Paste invite token…"
              className="font-mono"
              required
            />
            {error && (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            )}
            <Button type="submit" disabled={busy || !token.trim()} className="w-full">
              {busy ? 'Joining…' : `Redeem Invite & Enter ${orgName}`}
            </Button>
            <div className="text-center">
              <Button type="button" variant="ghost" size="xs" onClick={onSignOut}>
                Sign out
              </Button>
            </div>
          </form>
        </CardContent>
      </Card>
    </div>
  )
}

export function HubApp({
  config,
  initialSetup,
  initialApps,
  initialRequests,
  onSignOut,
}: {
  config: HubConfig
  initialSetup: MySetupResult
  initialApps: AppSummary[]
  initialRequests: AccessRequest[]
  onSignOut: () => void
}) {
  const orgName = config.org_name
  const logoSrc = resolveLogoSrc(config)
  const [page, setPage] = useState<PageId>('home')
  const [returnPage, setReturnPage] = useState<'home' | 'catalog'>('home')
  const [setup, setSetup] = useState<MySetupResult>(initialSetup)
  const [apps, setApps] = useState<AppSummary[]>(initialApps)
  const [pinnedSlugs, setPinnedSlugs] = useState<string[]>(() =>
    loadPinnedSlugs(initialSetup, initialApps),
  )

  const [selectedSlug, setSelectedSlug] = useState<string | null>(null)
  const [detail, setDetail] = useState<AppDetail | null>(null)
  const [loadingDetail, setLoadingDetail] = useState(false)

  const [requests, setRequests] = useState<AccessRequest[]>(initialRequests)
  const [bundles, setBundles] = useState<Bundle[]>([])
  const [members, setMembers] = useState<MembersResult | null>(null)
  const [loadingAccess, setLoadingAccess] = useState(false)

  const [refreshing, setRefreshing] = useState(false)
  const [toast, setToast] = useState<string | null>(null)

  const [showInvite, setShowInvite] = useState(false)
  const [requestTarget, setRequestTarget] = useState<AppSummary | null>(null)
  const [transfer, setTransfer] = useState<AppRecord | null>(null)
  const [editingApp, setEditingApp] = useState<AppRecord | null>(null)

  const isAdmin = setup.hub_role === 'admin'
  const ownedSlugs = useMemo(
    () => new Set(apps.filter((a) => a.owner_iss === setup.iss && a.owner_sub === setup.sub).map((a) => a.slug)),
    [apps, setup.iss, setup.sub],
  )

  const notify = useCallback((msg: string) => {
    setToast(msg)
    setTimeout(() => setToast((cur) => (cur === msg ? null : cur)), 3500)
  }, [])

  const togglePin = useCallback(
    (slug: string) => {
      setPinnedSlugs((prev) => {
        const next = prev.includes(slug) ? prev.filter((s) => s !== slug) : [slug, ...prev]
        try {
          window.localStorage.setItem(`mstack-hub:pinned:${setup.iss}:${setup.sub}`, JSON.stringify(next))
        } catch {
          // ignore storage errors
        }
        return next
      })
    },
    [setup.iss, setup.sub],
  )

  const refreshAll = useCallback(async (closeDetail = false) => {
    setRefreshing(true)
    try {
      const [s, a, r] = await Promise.all([
        mcpCall<MySetupResult>('my_setup'),
        mcpCall<{ apps: AppSummary[] }>('apps_list'),
        mcpCall<{ requests: AccessRequest[] }>('access_requests_list').catch(() => ({
          requests: [] as AccessRequest[],
        })),
      ])
      setSetup(s)
      setApps(a.apps)
      setRequests(r.requests)
      if (selectedSlug && !closeDetail) {
        const d = await mcpCall<AppDetail>('app_get', { slug: selectedSlug })
        setDetail(d)
      }
    } catch (err) {
      notify(err instanceof Error ? err.message : 'Refresh failed')
    } finally {
      setRefreshing(false)
    }
  }, [notify, selectedSlug])

  const loadNotifications = useCallback(async () => {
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
      notify(err instanceof Error ? err.message : 'Could not load notifications')
    } finally {
      setLoadingAccess(false)
    }
  }, [isAdmin, notify])

  const navigateTo = useCallback(
    (next: PageId) => {
      setPage(next)
      setSelectedSlug(null)
      setDetail(null)
      if (next === 'notifications') {
        void loadNotifications()
      }
    },
    [loadNotifications],
  )

  const openApp = useCallback(
    async (slug: string, from: 'home' | 'catalog' = 'catalog') => {
      setReturnPage(from)
      setPage('catalog')
      setSelectedSlug(slug)
      setLoadingDetail(true)
      try {
        const d = await mcpCall<AppDetail>('app_get', { slug })
        setDetail(d)
      } catch (err) {
        notify(err instanceof Error ? err.message : 'Could not load app details')
      } finally {
        setLoadingDetail(false)
      }
    },
    [notify],
  )

  const actionablePendingCount = useMemo(
    () =>
      requests.filter(
        (r) =>
          r.status === 'pending' &&
          (isAdmin || (ownedSlugs.has(r.app_slug) && (r.iss !== setup.iss || r.sub !== setup.sub))),
      ).length,
    [isAdmin, ownedSlugs, requests, setup.iss, setup.sub],
  )

  const staleApps = useMemo<StaleAppItem[]>(() => {
    const thresholdDays = config.stale_days > 0 ? config.stale_days : 90
    const nowMs = Date.now()
    return apps
      .flatMap((app) => {
        if (app.status !== 'live' || app.kind !== 'mcp' || !app.mcp_resource) return []
        if (!isAdmin && !ownedSlugs.has(app.slug)) return []
        const lastMs = Math.max(
          Date.parse(app.last_used_at ?? '') || 0,
          Date.parse(app.review_since ?? '') || 0,
        )
        const inactiveDays = Math.floor((nowMs - lastMs) / 86_400_000)
        return lastMs && inactiveDays >= thresholdDays ? [{ app, inactiveDays }] : []
      })
      .sort((a, b) => b.inactiveDays - a.inactiveDays)
  }, [apps, config.stale_days, isAdmin, ownedSlugs])

  const notificationCount = actionablePendingCount + staleApps.length

  const navItems: Array<{ id: 'catalog' | 'setup'; label: string }> = [
    { id: 'catalog', label: 'Catalog' },
    { id: 'setup', label: 'Add to Claude' },
  ]

  return (
    <div className="min-h-screen bg-background text-foreground">
      {/* Clean, Wider Single-Row Header */}
      <header className="sticky top-0 z-20 border-b bg-background/85 backdrop-blur">
        <div className="mx-auto flex h-14 max-w-7xl items-center justify-between gap-4 px-6">
          <div className="flex items-center gap-7">
            <button
              type="button"
              onClick={() => navigateTo('home')}
              className="flex items-center gap-2.5 text-left focus-visible:outline-none"
            >
              {logoSrc ? (
                <img src={logoSrc} alt={orgName} className="size-8 rounded-lg object-contain" />
              ) : (
                <div className="flex size-8 items-center justify-center rounded-lg bg-primary font-mono text-xs font-bold text-primary-foreground">
                  {orgName.slice(0, 1).toUpperCase()}
                </div>
              )}
              <span className="text-sm font-semibold tracking-tight">{orgName}</span>
            </button>

            <nav aria-label="Primary" className="flex items-center gap-1">
              {navItems.map((item) => {
                const active =
                  (item.id === page && !selectedSlug) ||
                  (item.id === 'catalog' && page === 'catalog' && Boolean(selectedSlug))
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => navigateTo(item.id)}
                    className={`rounded-lg px-3 py-1.5 text-sm transition-colors ${
                      active
                        ? 'bg-accent font-medium text-foreground'
                        : 'text-muted-foreground hover:text-foreground'
                    }`}
                  >
                    {item.label}
                  </button>
                )
              })}
            </nav>
          </div>

          <div className="flex items-center gap-2">
            <Button type="button" size="sm" onClick={() => navigateTo('create')}>
              <Plus className="size-4" />
              <span className="hidden sm:inline">New App</span>
            </Button>

            {/* Notifications / Approvals Bell */}
            <Button
              type="button"
              variant={page === 'notifications' ? 'secondary' : 'ghost'}
              size="icon"
              onClick={() => navigateTo('notifications')}
              title={
                notificationCount > 0
                  ? `${notificationCount} open notifications`
                  : 'Notifications & Approvals'
              }
              aria-label="Notifications and approvals"
              className="relative"
            >
              <Bell className="size-4" />
              {notificationCount > 0 && (
                <span className="absolute -top-0.5 -right-0.5 flex min-w-4 items-center justify-center rounded-full bg-destructive px-1 text-[10px] font-semibold leading-4 text-white">
                  {notificationCount}
                </span>
              )}
            </Button>

            {/* User Account Menu */}
            <DropdownMenu>
              <DropdownMenuTrigger
                render={
                  <Button
                    type="button"
                    variant="ghost"
                    size="icon"
                    aria-label="Account menu"
                    title="Account & settings"
                  >
                    <User className="size-4" />
                  </Button>
                }
              />
              <DropdownMenuContent align="end" className="w-60">
                <DropdownMenuGroup>
                  <DropdownMenuLabel className="space-y-1">
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-xs font-medium text-foreground">Account</span>
                      <Badge variant="secondary" className="h-5 text-[10px]">
                        {setup.hub_role ?? 'member'}
                      </Badge>
                    </div>
                    <p className="break-all font-mono text-[11px] font-normal text-muted-foreground">
                      {setup.sub}
                    </p>
                    <p className="break-all text-[11px] font-normal text-muted-foreground">{setup.iss}</p>
                    {setup.bundles.length > 0 && (
                      <p className="text-[11px] font-normal text-muted-foreground">
                        Teams: {setup.bundles.join(', ')}
                      </p>
                    )}
                  </DropdownMenuLabel>
                </DropdownMenuGroup>

                <DropdownMenuSeparator />

                <DropdownMenuItem onClick={() => navigateTo('notifications')}>
                  <Shield className="size-4" />
                  {isAdmin ? 'Approvals & Access' : 'Notifications'}
                  {notificationCount > 0 && (
                    <Badge variant="destructive" className="ml-auto h-5 px-1.5 text-[10px]">
                      {notificationCount}
                    </Badge>
                  )}
                </DropdownMenuItem>
                <DropdownMenuItem onClick={() => void refreshAll()} disabled={refreshing}>
                  <RefreshCw className={`size-4 ${refreshing ? 'animate-spin' : ''}`} />
                  Refresh live data
                </DropdownMenuItem>

                <DropdownMenuSeparator />

                <DropdownMenuItem variant="destructive" onClick={onSignOut}>
                  <LogOut className="size-4" />
                  Sign out
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        </div>
      </header>

      <main className="mx-auto max-w-7xl px-6 py-8 pb-24">
        {page === 'create' ? (
          <CreateAppView
            apps={apps}
            onBack={() => navigateTo('home')}
            onCreated={async () => {
              notify('Private draft reserved in catalog')
              await refreshAll()
            }}
            onOpenApp={(slug) => void openApp(slug, 'catalog')}
          />
        ) : page === 'home' ? (
          <HomeView
            config={config}
            apps={apps}
            pinnedSlugs={pinnedSlugs}
            onTogglePin={togglePin}
            onOpenApp={(slug) => void openApp(slug, 'home')}
            onOpenCatalog={() => navigateTo('catalog')}
            onOpenConnectAi={() => navigateTo('setup')}
            onOpenCreateApp={() => navigateTo('create')}
          />
        ) : page === 'setup' ? (
          <MySetupView setup={setup} onOpenApp={(slug) => void openApp(slug, 'catalog')} />
        ) : page === 'notifications' ? (
          <div className="space-y-6">
            <div>
              <h1 className="text-xl font-semibold tracking-tight">
                {isAdmin || ownedSlugs.size > 0
                  ? 'Approvals & Access'
                  : 'Notifications & Requests'}
              </h1>
              <p className="text-sm text-muted-foreground">
                {isAdmin
                  ? 'Review pending access requests, team bundles, and member invitations.'
                  : ownedSlugs.size > 0
                    ? 'Approve access requests for apps you own and track your own requests.'
                    : 'Track the status of your access requests and team bundles.'}
              </p>
            </div>
            <AccessView
              loading={loadingAccess}
              isAdmin={isAdmin}
              currentIss={setup.iss}
              currentSub={setup.sub}
              ownedSlugs={ownedSlugs}
              requests={requests}
              staleApps={staleApps}
              staleDays={config.stale_days}
              bundles={bundles}
              members={members}
              onSuspend={async (member) => {
                try {
                  await mcpCall('member_suspend', { iss: member.iss, sub: member.sub, suspended: !member.suspended })
                  notify(member.suspended ? 'Hub access restored' : 'Hub access suspended')
                  await loadNotifications()
                } catch (err) {
                  notify(err instanceof Error ? err.message : 'Could not change Hub access')
                }
              }}
              onResolveRequest={async (req, decision) => {
                await mcpCall('access_request_resolve', {
                  request_id: req.id,
                  decision,
                })
                notify(
                  decision === 'approve'
                    ? `Approved ${req.app_slug}:${req.requested_role}`
                    : 'Request denied',
                )
                await refreshAll()
              }}
              onKeepAppActive={async (app) => {
                await mcpCall('app_keep_active', { slug: app.slug })
                notify(`Marked ${app.name} as active`)
                await refreshAll()
              }}
              onArchiveApp={async (app) => {
                await mcpCall('app_publish', {
                  slug: app.slug,
                  visibility: 'private',
                  status: 'deprecated',
                })
                notify(`Archived ${app.name}`)
                await refreshAll()
              }}
              onOpenApp={(slug) => void openApp(slug, 'catalog')}
              onOpenInvite={() => setShowInvite(true)}
            />
          </div>
        ) : selectedSlug ? (
          <AppDetailView
            detail={detail}
            loading={loadingDetail}
            isAdmin={isAdmin}
            currentIss={setup.iss}
            currentSub={setup.sub}
            pinned={pinnedSlugs.includes(selectedSlug)}
            backLabel={returnPage === 'home' ? 'Back to Home' : 'Back to Catalog'}
            onTogglePin={togglePin}
            onBack={() => {
              setSelectedSlug(null)
              setDetail(null)
              setPage(returnPage)
            }}
            onRequestAccess={(app) => setRequestTarget(app)}
            onEdit={(app) => setEditingApp(app)}
            onTransfer={setTransfer}
            onPublish={async (app, visibility) => {
              try {
                await mcpCall('app_publish', { slug: app.slug, visibility, status: 'live' })
                notify(visibility === 'private' ? 'Private endpoint activated' : `Published ${app.name} to the organization`)
                await refreshAll()
              } catch (err) {
                notify(err instanceof Error ? err.message : 'Could not activate app')
              }
            }}
            onDelete={async (app) => {
              await mcpCall('app_delete', { slug: app.slug })
              notify(`Deleted ${app.name}`)
              setSelectedSlug(null)
              setDetail(null)
              await refreshAll()
            }}
          />
        ) : (
          <CatalogView
            apps={apps}
            currentIss={setup.iss}
            currentSub={setup.sub}
            pinnedSlugs={pinnedSlugs}
            onTogglePin={togglePin}
            onOpenApp={(slug) => void openApp(slug, 'catalog')}
          />
        )}
      </main>

      {/* Dialogs (100% standard shadcn/ui Dialog, ESC closes cleanly) */}
      <RequestAccessDialog
        app={requestTarget}
        onClose={() => setRequestTarget(null)}
        onSubmitted={async () => {
          notify('Access request submitted')
          await refreshAll()
          if (page === 'notifications') await loadNotifications()
        }}
      />

      {transfer && (
        <TransferDialog
          app={transfer}
          issuer={setup.iss}
          onClose={() => setTransfer(null)}
          onTransferred={async () => {
            setTransfer(null)
            navigateTo('catalog')
            await refreshAll(true)
            notify('Ownership transferred')
          }}
        />
      )}

      {editingApp && (
        <EditAppDialog
          key={editingApp.slug}
          app={editingApp}
          onClose={() => setEditingApp(null)}
          onSaved={async () => {
            notify('App updated')
            await refreshAll()
          }}
        />
      )}

      <CreateInviteDialog
        open={showInvite}
        bundles={bundles}
        onOpenChange={setShowInvite}
        onCreated={loadNotifications}
      />

      {toast && (
        <div className="fixed bottom-5 left-1/2 z-50 -translate-x-1/2">
          <Alert className="w-auto rounded-full px-4 py-2 shadow-lg">
            <AlertDescription className="text-xs font-medium">{toast}</AlertDescription>
          </Alert>
        </div>
      )}
    </div>
  )
}
