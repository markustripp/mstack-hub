import { Archive, Check, Clock, Shield, UserPlus, Users, X } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import type { AccessRequest, AppSummary, Bundle, Member, MembersResult } from '@/types/hub'

export type StaleAppItem = {
  app: AppSummary
  inactiveDays: number
}

export function AccessView({
  loading,
  isAdmin,
  currentSub,
  currentIss,
  ownedSlugs,
  requests,
  staleApps,
  staleDays,
  bundles,
  members,
  onSuspend,
  onResolveRequest,
  onKeepAppActive,
  onArchiveApp,
  onOpenApp,
  onOpenInvite,
}: {
  loading: boolean
  isAdmin: boolean
  currentSub: string
  currentIss: string
  ownedSlugs: Set<string>
  requests: AccessRequest[]
  staleApps: StaleAppItem[]
  staleDays: number
  bundles: Bundle[]
  members: MembersResult | null
  onSuspend: (member: Member) => Promise<void>
  onResolveRequest: (req: AccessRequest, decision: 'approve' | 'deny') => Promise<void>
  onKeepAppActive: (app: AppSummary) => Promise<void>
  onArchiveApp: (app: AppSummary) => Promise<void>
  onOpenApp: (slug: string) => void
  onOpenInvite: () => void
}) {
  if (loading) {
    return (
      <Card>
        <CardContent className="py-12 text-center text-sm text-muted-foreground">
          Loading access &amp; approvals…
        </CardContent>
      </Card>
    )
  }

  const actionablePending = requests.filter(
    (r) =>
      r.status === 'pending' &&
      (isAdmin || (ownedSlugs.has(r.app_slug) && (r.iss !== currentIss || r.sub !== currentSub))),
  )
  const otherRequests = requests.filter((r) => !actionablePending.some((p) => p.id === r.id))

  return (
    <div className="space-y-6">
      {/* Pending approvals waiting on YOU (Hub Admin or App Owner) */}
      <Card>
        <CardHeader>
          <div className="flex items-center justify-between gap-2">
            <div className="space-y-1">
              <CardTitle className="flex items-center gap-2 text-base">
                <Shield className="size-4" />
                Waiting for your decision
              </CardTitle>
              <CardDescription>
                {isAdmin
                  ? 'Pending access requests across the organization.'
                  : 'Pending access requests for apps you own (no self-approval).'}
              </CardDescription>
            </div>
            <Badge variant={actionablePending.length > 0 ? 'default' : 'secondary'}>
              {actionablePending.length} pending
            </Badge>
          </div>
        </CardHeader>

        <CardContent>
          {actionablePending.length === 0 ? (
            <p className="text-sm text-muted-foreground">No pending requests waiting on you.</p>
          ) : (
            <div className="space-y-3">
              {actionablePending.map((req) => (
                <div
                  key={req.id}
                  className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border p-4"
                >
                  <div className="space-y-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-sm font-semibold">{req.app_slug}</span>
                      <Badge variant="secondary" className="font-mono text-xs">
                        {req.requested_role}
                      </Badge>
                      {ownedSlugs.has(req.app_slug) && !isAdmin && (
                        <Badge variant="outline" className="text-[10px]">
                          You are App Owner
                        </Badge>
                      )}
                    </div>
                    <p className="text-xs text-muted-foreground">
                      <span className="font-medium text-foreground">
                        {req.requester_label || req.sub}
                      </span>
                      {req.reason ? `: “${req.reason}”` : ''}
                    </p>
                  </div>

                  <div className="flex items-center gap-2">
                    <Button
                      type="button"
                      size="sm"
                      onClick={() => void onResolveRequest(req, 'approve')}
                    >
                      <Check className="size-3.5" />
                      Approve
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      variant="outline"
                      onClick={() => void onResolveRequest(req, 'deny')}
                    >
                      <X className="size-3.5" />
                      Deny
                    </Button>
                  </div>
                </div>
              ))}
            </div>
          )}
        </CardContent>
      </Card>

      {/* Inactive Apps needing review */}
      {staleApps.length > 0 && (
        <Card>
          <CardHeader>
            <div className="flex items-center justify-between gap-2">
              <div className="space-y-1">
                <CardTitle className="flex items-center gap-2 text-base">
                  <Clock className="size-4" />
                  Inactive apps ({staleDays}+ days)
                </CardTitle>
                <CardDescription>
                  Keep an app active to restart the review period. Only Hub admins can archive apps.
                </CardDescription>
              </div>
              <Badge variant="secondary">{staleApps.length} inactive</Badge>
            </div>
          </CardHeader>

          <CardContent className="space-y-3">
            {staleApps.map(({ app, inactiveDays }) => (
              <div
                key={app.slug}
                className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border p-4"
              >
                <div className="space-y-1">
                  <div className="flex flex-wrap items-center gap-2">
                    <button
                      type="button"
                      onClick={() => onOpenApp(app.slug)}
                      className="text-sm font-semibold hover:underline"
                    >
                      {app.name}
                    </button>
                    <Badge variant="outline" className="text-[11px] font-normal">
                      {inactiveDays} days inactive
                    </Badge>
                  </div>
                  <p className="text-xs text-muted-foreground">
                    No successful role lookups in the last {inactiveDays} days.
                  </p>
                </div>

                <div className="flex items-center gap-2">
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    onClick={() => void onKeepAppActive(app)}
                  >
                    <Check className="size-3.5" />
                    Keep active
                  </Button>
                  {isAdmin && (
                    <Button
                      type="button"
                      size="sm"
                      variant="destructive"
                      onClick={() => void onArchiveApp(app)}
                    >
                      <Archive className="size-3.5" />
                      Archive
                    </Button>
                  )}
                </div>
              </div>
            ))}
          </CardContent>
        </Card>
      )}

      {/* Request History & My Requests */}
      <Card>
        <CardHeader>
          <div className="flex items-center justify-between">
            <CardTitle className="text-base">
              {isAdmin ? 'Recent Requests' : 'My Access Requests'}
            </CardTitle>
            <span className="text-xs text-muted-foreground">{otherRequests.length} items</span>
          </div>
        </CardHeader>
        <CardContent>
          {otherRequests.length === 0 ? (
            <p className="text-sm text-muted-foreground">No requests in history yet.</p>
          ) : (
            <div className="space-y-2.5">
              {otherRequests.map((req) => (
                <div
                  key={req.id}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border px-4 py-3"
                >
                  <div>
                    <div className="flex items-center gap-2">
                      <span className="text-sm font-medium">{req.app_slug}</span>
                      <Badge variant="secondary" className="font-mono text-xs">
                        {req.requested_role}
                      </Badge>
                      <Badge
                        variant={
                          req.status === 'approved'
                            ? 'default'
                            : req.status === 'denied'
                              ? 'destructive'
                              : 'outline'
                        }
                      >
                        {req.status}
                      </Badge>
                    </div>
                    <p className="mt-0.5 text-xs text-muted-foreground">
                      {req.requester_label || req.sub}
                      {req.reason ? `: “${req.reason}”` : ''}
                    </p>
                  </div>
                </div>
              ))}
            </div>
          )}
        </CardContent>
      </Card>

      {/* Role Bundles */}
      <Card>
        <CardHeader>
          <div className="flex items-center justify-between">
            <div className="space-y-1">
              <CardTitle className="text-base">Role Bundles</CardTitle>
              <CardDescription>
                Department bundles grant a curated set of apps and roles in one step.
              </CardDescription>
            </div>
            <Badge variant="secondary">{bundles.length} bundles</Badge>
          </div>
        </CardHeader>
        <CardContent>
          <div className="grid gap-3 sm:grid-cols-2">
            {bundles.map((b) => (
              <div key={b.slug} className="space-y-2 rounded-2xl border p-4">
                <div>
                  <h3 className="text-sm font-semibold">{b.name}</h3>
                  {b.description && (
                    <p className="text-xs text-muted-foreground">{b.description}</p>
                  )}
                </div>
                <div className="flex flex-wrap gap-1.5">
                  {b.apps.map((a) => (
                    <Badge
                      key={`${b.slug}-${a.app_slug}`}
                      variant="outline"
                      className="font-mono text-[11px]"
                    >
                      {a.app_slug}:{a.role}
                    </Badge>
                  ))}
                </div>
              </div>
            ))}
          </div>
        </CardContent>
      </Card>

      {/* Members & Invites (Hub Admin only) */}
      {isAdmin && members && (
        <Card>
          <CardHeader>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="space-y-1">
                <CardTitle className="flex items-center gap-2 text-base">
                  <Users className="size-4" />
                  Team &amp; Zero-PII Invites
                </CardTitle>
                <CardDescription>
                  Users are identified strictly by <code className="font-mono">(iss, sub)</code>.
                  No emails or passwords are stored here.
                </CardDescription>
              </div>
              <Button type="button" size="sm" onClick={onOpenInvite}>
                <UserPlus className="size-3.5" />
                Create Invite
              </Button>
            </div>
          </CardHeader>
          <CardContent className="space-y-4">
            <div className="space-y-2">
              {members.members.map((m) => (
                <div
                  key={`${m.iss}-${m.sub}`}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-2xl border px-4 py-2.5"
                >
                  <div>
                    <p className="text-sm font-medium">{m.label || m.sub}</p>
                    <p className="font-mono text-[11px] text-muted-foreground break-all">{m.sub} · {m.iss}</p>
                  </div>
                  <div className="flex items-center gap-2">
                    <Badge variant={m.suspended ? 'destructive' : 'secondary'}>{m.suspended ? 'Suspended' : m.role}</Badge>
                    {(currentSub !== m.sub || currentIss !== m.iss) && (
                      <Button type="button" variant="outline" size="sm" onClick={() => {
                        const action = m.suspended ? 'Restore' : 'Suspend'
                        if (window.confirm(`${action} Hub access for ${m.sub} (${m.iss})? App ownership stays unchanged.`)) {
                          void onSuspend(m)
                        }
                      }}>
                        {m.suspended ? 'Restore access' : 'Suspend'}
                      </Button>
                    )}
                  </div>
                </div>
              ))}
            </div>

            {members.invites.length > 0 && (
              <div className="space-y-2 border-t pt-4">
                <p className="text-xs font-medium text-muted-foreground">Open one-time invites</p>
                {members.invites.map((inv) => (
                  <div
                    key={inv.id}
                    className="flex items-center justify-between gap-2 rounded-xl border bg-muted/30 px-3.5 py-2 text-xs"
                  >
                    <span>
                      <span className="font-medium">{inv.label || inv.id}</span> · {inv.role}
                    </span>
                    <span className="font-mono text-[11px] text-muted-foreground">
                      expires {new Date(inv.expires_at).toLocaleDateString()}
                    </span>
                  </div>
                ))}
              </div>
            )}
          </CardContent>
        </Card>
      )}
    </div>
  )
}
