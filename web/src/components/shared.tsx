import { useState } from 'react'
import { ArrowUpRight, Check, Copy, Lock, Sparkles, Star } from 'lucide-react'
import type { MockPersona, MockPersonaId } from '@/api/mock'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import type { AppKind, AppSummary } from '@/types/hub'

export const KIND_LABELS: Record<AppKind, string> = {
  mcp: 'App & MCP',
  webapp: 'Web App',
  'claude-app': 'Internal App',
  'external-mcp': 'External Connector',
}

const CATEGORY_MAP: Array<[string, string]> = [
  ['marketing', 'Marketing'],
  ['cms', 'Marketing'],
  ['brand', 'Marketing'],
  ['campaigns', 'Marketing'],
  ['operations', 'Operations'],
  ['ops', 'Operations'],
  ['projects', 'Operations'],
  ['finance', 'Finance'],
  ['engineering', 'Engineering'],
  ['releases', 'Engineering'],
  ['knowledge', 'Knowledge'],
  ['data', 'Data'],
  ['analytics', 'Data'],
  ['sales', 'Sales'],
  ['crm', 'Sales'],
  ['commerce', 'Sales'],
]

export function appCategory(app: Pick<AppSummary, 'tags' | 'kind'>): string {
  const lower = app.tags.map((t) => t.toLowerCase())
  for (const [needle, label] of CATEGORY_MAP) {
    if (lower.includes(needle)) return label
  }
  if (app.kind === 'external-mcp') return 'External'
  return 'Internal'
}

export function appInitials(name: string): string {
  const parts = name
    .trim()
    .split(/\s+/)
    .filter((p) => /[a-z0-9]/i.test(p))
  if (parts.length === 0) return 'AP'
  if (parts.length === 1) return parts[0].slice(0, 2).toUpperCase()
  return `${parts[0][0]}${parts[1][0]}`.toUpperCase()
}

export function isVerifiedApp(app: Pick<AppSummary, 'tags' | 'visibility' | 'status'>): boolean {
  return app.visibility === 'public' && app.status === 'live' && app.tags.includes('verified')
}

export function HealthDot({ status }: { status: string }) {
  if (status === 'up') {
    return (
      <span className="inline-flex items-center gap-1.5 text-xs font-medium text-emerald-600 dark:text-emerald-400">
        <span className="size-2 rounded-full bg-emerald-500" />
        Live
      </span>
    )
  }
  if (status === 'down') {
    return (
      <span className="inline-flex items-center gap-1.5 text-xs font-medium text-destructive">
        <span className="size-2 rounded-full bg-destructive" />
        Down
      </span>
    )
  }
  if (status === 'external') {
    return (
      <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
        <span className="size-2 rounded-full bg-muted-foreground/60" />
        External
      </span>
    )
  }
  return (
    <span className="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
      <span className="size-2 rounded-full bg-muted-foreground/40" />
      {status}
    </span>
  )
}

export function AppCard({
  app,
  pinned,
  onTogglePin,
  onOpen,
}: {
  app: AppSummary
  pinned: boolean
  onTogglePin?: (slug: string) => void
  onOpen: (slug: string) => void
}) {
  const category = appCategory(app)
  const isDraft = app.visibility === 'private' || app.status === 'draft'
  const isDown = app.health_status === 'down'
  const isExternal = app.kind === 'external-mcp'
  const isLocked = !app.has_access && !isExternal

  return (
    <div
      role="button"
      tabIndex={0}
      onClick={() => onOpen(app.slug)}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault()
          onOpen(app.slug)
        }
      }}
      className="group relative flex flex-col justify-between gap-4 rounded-2xl border bg-card p-5 text-left transition-colors hover:border-foreground/20 hover:bg-accent/25 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
    >
      <div className="space-y-3">
        <div className="flex items-start justify-between gap-3">
          <div className="flex min-w-0 items-center gap-3">
            <div className="flex size-10 shrink-0 items-center justify-center rounded-xl border bg-muted/60 font-mono text-xs font-semibold tracking-tight text-foreground">
              {appInitials(app.name)}
            </div>
            <div className="min-w-0">
              <h3 className="truncate text-[15px] font-semibold tracking-tight text-foreground">
                {app.name}
              </h3>
              <p className="text-xs text-muted-foreground">{category}</p>
            </div>
          </div>

          {onTogglePin && (
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation()
                onTogglePin(app.slug)
              }}
              aria-label={pinned ? `Unpin ${app.name}` : `Pin ${app.name}`}
              title={pinned ? 'Remove from favorites' : 'Add to favorites'}
              className={`rounded-lg p-1.5 transition-opacity ${
                pinned
                  ? 'text-foreground opacity-100'
                  : 'text-muted-foreground opacity-0 group-hover:opacity-100 hover:text-foreground focus-visible:opacity-100'
              }`}
            >
              <Star className={`size-4 ${pinned ? 'fill-current' : ''}`} />
            </button>
          )}
        </div>

        <p className="line-clamp-2 text-sm leading-relaxed text-muted-foreground">
          {app.tagline || 'No description provided yet.'}
        </p>
      </div>

      <div className="flex items-center justify-between gap-2 pt-1 text-xs text-muted-foreground">
        <div className="flex items-center gap-2">
          {isDraft && (
            <Badge variant="outline" className="h-5 px-2 text-[11px] font-normal">
              Draft
            </Badge>
          )}
          {isDown && (
            <Badge variant="destructive" className="h-5 px-2 text-[11px] font-normal">
              Offline
            </Badge>
          )}
          {isExternal && (
            <Badge variant="secondary" className="h-5 px-2 text-[11px] font-normal">
              External
            </Badge>
          )}
          {!isDraft && !isDown && !isExternal && (
            <span className="text-muted-foreground/80">
              {app.mcp_resource ? 'Web & Claude' : 'Web App'}
            </span>
          )}
        </div>

        {isLocked ? (
          <span className="inline-flex items-center gap-1 font-medium text-muted-foreground">
            <Lock className="size-3" />
            Request access
          </span>
        ) : (
          <ArrowUpRight className="size-4 text-muted-foreground/60 transition-transform group-hover:translate-x-0.5 group-hover:-translate-y-0.5 group-hover:text-foreground" />
        )}
      </div>
    </div>
  )
}

export function CopyButton({
  value,
  label = 'Copy',
  size = 'sm',
  variant = 'outline',
}: {
  value: string
  label?: string
  size?: 'xs' | 'sm' | 'default'
  variant?: 'outline' | 'secondary' | 'ghost' | 'default'
}) {
  const [copied, setCopied] = useState(false)

  const handleCopy = async () => {
    await navigator.clipboard.writeText(value)
    setCopied(true)
    setTimeout(() => setCopied(false), 1600)
  }

  return (
    <Button
      type="button"
      size={size}
      variant={variant}
      onClick={(e) => {
        e.stopPropagation()
        void handleCopy()
      }}
    >
      {copied ? <Check className="size-3.5 text-emerald-500" /> : <Copy className="size-3.5" />}
      {copied ? 'Copied' : label}
    </Button>
  )
}

export function DevPersonaBar({
  personas,
  activeId,
  onSelect,
}: {
  personas: MockPersona[]
  activeId: MockPersonaId
  onSelect: (id: MockPersonaId) => void
}) {
  return (
    <div className="fixed right-4 bottom-4 z-40 flex items-center gap-2 rounded-full border bg-popover/95 px-3 py-1.5 shadow-lg backdrop-blur">
      <Badge variant="secondary" className="gap-1">
        <Sparkles className="size-3" />
        DEV Mock
      </Badge>
      <div className="flex items-center gap-1">
        {personas.map((p) => (
          <Button
            key={p.id}
            type="button"
            size="xs"
            variant={p.id === activeId ? 'default' : 'ghost'}
            onClick={() => onSelect(p.id)}
          >
            {p.roleLabel}
          </Button>
        ))}
      </div>
    </div>
  )
}
