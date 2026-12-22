import {
  ArrowLeft,
  ExternalLink,
  Globe,
  Lock,
  Pencil,
  Shield,
  Star,
  Trash2,
} from 'lucide-react'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import type { AppDetail, AppRecord } from '@/types/hub'
import { DevelopmentPanel } from './development-panel'
import { Markdown } from './markdown'
import { appCategory, appInitials, CopyButton, HealthDot } from './shared'

export function AppDetailView({
  detail,
  loading,
  isAdmin,
  currentSub,
  currentIss,
  pinned,
  backLabel = 'Back to Catalog',
  onTogglePin,
  onBack,
  onRequestAccess,
  onEdit,
  onUpdated,
  onPublish,
  onTransfer,
  onDelete,
}: {
  detail: AppDetail | null
  loading: boolean
  isAdmin: boolean
  currentSub: string
  currentIss: string
  pinned: boolean
  backLabel?: string
  onTogglePin: (slug: string) => void
  onBack: () => void
  onRequestAccess: (app: AppRecord) => void
  onUpdated: () => Promise<void>
  onEdit: (app: AppRecord) => void
  onPublish: (app: AppRecord, visibility: 'private' | 'public') => Promise<void>
  onTransfer: (app: AppRecord) => void
  onDelete: (app: AppRecord) => Promise<void>
}) {
  if (loading || !detail) {
    return (
      <div className="space-y-4">
        <Button type="button" variant="ghost" size="sm" onClick={onBack}>
          <ArrowLeft className="size-4" />
          {backLabel}
        </Button>
        <Card>
          <CardContent className="py-12 text-center text-sm text-muted-foreground">
            Loading app details…
          </CardContent>
        </Card>
      </div>
    )
  }

  const { app, install_commands } = detail
  const isOwner = app.owner_iss === currentIss && app.owner_sub === currentSub
  const canEdit = isAdmin || (app.visibility === 'private' && isOwner)

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <Button type="button" variant="ghost" size="sm" onClick={onBack} className="-ml-2">
          <ArrowLeft className="size-4" />
          {backLabel}
        </Button>

        <div className="flex flex-wrap items-center gap-2">
          <Button
            type="button"
            size="sm"
            variant="ghost"
            onClick={() => onTogglePin(app.slug)}
          >
            <Star className={`size-3.5 ${pinned ? 'fill-current' : ''}`} />
            {pinned ? 'Pinned' : 'Favorite'}
          </Button>
          {app.url && (
            <Button
              type="button"
              size="sm"
              variant="outline"
              onClick={() => window.open(app.url, '_blank', 'noopener,noreferrer')}
            >
              Open App
              <ExternalLink className="size-3.5" />
            </Button>
          )}
          {app.status === 'live' && app.kind !== 'external-mcp' && app.my_role !== 'admin' && (
            <Button
              type="button"
              size="sm"
              variant={app.has_access ? 'outline' : 'default'}
              onClick={() => onRequestAccess(app)}
            >
              <Shield className="size-3.5" />
              {app.has_access ? 'Request Higher Role' : 'Request Access'}
            </Button>
          )}
          {canEdit && (
            <Button type="button" size="sm" variant="outline" onClick={() => onEdit(app)}>
              <Pencil className="size-3.5" />
              Edit
            </Button>
          )}
          {(isAdmin || isOwner) && (
            <Button type="button" size="sm" variant="outline" onClick={() => onTransfer(app)}>
              Transfer ownership
            </Button>
          )}
          {isAdmin && app.visibility === 'private' && (
            <Button type="button" size="sm" onClick={() => void onPublish(app, 'public')}>
              <Globe className="size-3.5" />
              Publish Org-Wide
            </Button>
          )}
          {isAdmin && (
            <Button
              type="button"
              size="sm"
              variant="destructive"
              onClick={() => void onDelete(app)}
            >
              <Trash2 className="size-3.5" />
              Delete
            </Button>
          )}
        </div>
      </div>

      {/* Header Summary Card */}
      <Card>
        <CardHeader>
          <div className="flex flex-wrap items-start justify-between gap-4">
            <div className="flex items-start gap-3.5">
              <div className="flex size-11 shrink-0 items-center justify-center rounded-2xl border bg-muted/60 font-mono text-sm font-semibold">
                {appInitials(app.name)}
              </div>
              <div className="space-y-1.5">
                <div className="flex flex-wrap items-center gap-2">
                  <CardTitle className="text-xl">{app.name}</CardTitle>
                  <Badge variant="secondary" className="font-normal">
                    {appCategory(app)}
                  </Badge>
                  {app.visibility === 'private' && (
                    <Badge variant="outline" className="gap-1 font-normal">
                      <Lock className="size-3" />
                      Private · {app.status}
                    </Badge>
                  )}
                  {isOwner && (
                    <Badge variant="outline" className="font-normal">
                      Owner
                    </Badge>
                  )}
                  {app.has_access && app.my_role && (
                    <Badge variant="outline" className="font-normal">
                      Your role: {app.my_role}
                    </Badge>
                  )}
                </div>
                {app.tagline && <CardDescription>{app.tagline}</CardDescription>}
              </div>
            </div>
            <HealthDot status={app.health_status} />
          </div>
        </CardHeader>

        <CardContent className="space-y-4">
          {detail.development && (
            <DevelopmentPanel key={app.slug + detail.development.stage} slug={app.slug}
              dev={detail.development} isAdmin={isAdmin} onUpdated={onUpdated} />
          )}
          <div className="grid gap-3 rounded-2xl border bg-muted/30 p-4 text-xs sm:grid-cols-2">
            <div>
              <span className="text-muted-foreground">Slug</span>
              <p className="mt-0.5 font-mono font-medium">{app.slug}</p>
            </div>
            <div>
              <span className="text-muted-foreground">Defined Roles</span>
              <p className="mt-0.5 font-mono font-medium">
                {app.roles.length > 0 ? app.roles.join(', ') : '-'}
              </p>
            </div>
            {app.health_url && (
              <div className="sm:col-span-2">
                <span className="text-muted-foreground">Health endpoint</span>
                <p className="mt-0.5 font-mono font-medium break-all">{app.health_url}</p>
              </div>
            )}
            {app.mcp_resource && (
              <div className="sm:col-span-2">
                <span className="text-muted-foreground">MCP Endpoint</span>
                <div className="mt-0.5 flex items-center justify-between gap-2">
                  <code className="truncate font-mono font-medium">{app.mcp_resource}</code>
                  <CopyButton value={app.mcp_resource} label="Copy URL" size="xs" />
                </div>
              </div>
            )}
            {app.repo_url && (
              <div className="sm:col-span-2">
                <span className="text-muted-foreground">Repository</span>
                <p className="mt-0.5">
                  <a
                    href={app.repo_url}
                    target="_blank"
                    rel="noreferrer"
                    className="inline-flex items-center gap-1 font-mono underline underline-offset-4"
                  >
                    {app.repo_url}
                    <ExternalLink className="size-3" />
                  </a>
                </p>
              </div>
            )}
          </div>

          {app.kind === 'mcp' && app.status === 'draft' && app.mcp_resource && (
            <Alert>
              <Shield className="size-4" />
              <AlertTitle>MCP endpoint awaiting approval</AlertTitle>
              <AlertDescription>
                A Hub admin must verify the endpoint before it can receive app roles.
                {isAdmin && app.visibility === 'private' && (
                  <Button type="button" size="sm" variant="outline" onClick={() => void onPublish(app, 'private')}>
                    Activate privately
                  </Button>
                )}
              </AlertDescription>
            </Alert>
          )}
          {app.status === 'live' && !app.has_access && app.kind !== 'external-mcp' && (
            <Alert>
              <Shield className="size-4" />
              <AlertTitle>You don’t have access to this service yet</AlertTitle>
              <AlertDescription className="flex flex-wrap items-center justify-between gap-3 pt-1">
                <span>
                  Click Request Access to notify the app owner or Hub admin. Once approved, setup
                  commands appear here immediately.
                </span>
                <Button type="button" size="sm" onClick={() => onRequestAccess(app)}>
                  Request Access
                </Button>
              </AlertDescription>
            </Alert>
          )}
        </CardContent>
      </Card>

      {/* Connect AI Client Card */}
      {install_commands && (
        <Card>
          <CardHeader>
            <CardTitle className="text-base">Add to Claude</CardTitle>
            <CardDescription>
              Connect this app to Claude and use it directly in chat. Just sign in with your
              company account.
            </CardDescription>
          </CardHeader>
          <CardContent>
            <Tabs defaultValue="desktop">
              <TabsList>
                <TabsTrigger value="desktop">Claude App</TabsTrigger>
                <TabsTrigger value="claude">Claude Code</TabsTrigger>
                <TabsTrigger value="codex">Codex</TabsTrigger>
                <TabsTrigger value="opencode">OpenCode</TabsTrigger>
              </TabsList>

              {(
                [
                  ['claude', install_commands.claude_code],
                  ['codex', install_commands.codex],
                  ['opencode', install_commands.opencode],
                  ['desktop', install_commands.claude_desktop],
                ] as const
              ).map(([tabKey, cmd]) => (
                <TabsContent key={tabKey} value={tabKey} className="mt-3">
                  <div className="flex items-start justify-between gap-3 rounded-2xl border bg-muted/40 p-3.5">
                    <pre className="overflow-x-auto font-mono text-xs whitespace-pre-wrap">
                      {cmd}
                    </pre>
                    <CopyButton value={cmd} label="Copy" size="xs" />
                  </div>
                </TabsContent>
              ))}
            </Tabs>
          </CardContent>
        </Card>
      )}

      {/* Usage & Docs */}
      {app.usage_md && (
        <Card>
          <CardHeader>
            <CardTitle className="text-base">Usage &amp; Example Prompts</CardTitle>
          </CardHeader>
          <CardContent>
            <Markdown content={app.usage_md} />
          </CardContent>
        </Card>
      )}
    </div>
  )
}
