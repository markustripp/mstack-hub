import { useMemo, useState } from 'react'
import {
  ArrowUpRight,
  LayoutGrid,
  List,
  Lock,
  Search,
  SlidersHorizontal,
  Star,
  X,
} from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { Separator } from '@/components/ui/separator'
import type { AppSummary } from '@/types/hub'
import { AppCard, appCategory, appInitials, isVerifiedApp } from './shared'

type ScopeFilter = 'all' | 'verified' | 'mine'
type AccessFilter = 'all' | 'ready' | 'locked'
type LayoutMode = 'grid' | 'list'

export function CatalogView({
  apps,
  currentSub,
  currentIss,
  pinnedSlugs,
  onTogglePin,
  onOpenApp,
}: {
  apps: AppSummary[]
  currentSub: string
  currentIss: string
  pinnedSlugs: string[]
  onTogglePin: (slug: string) => void
  onOpenApp: (slug: string) => void
}) {
  const [query, setQuery] = useState('')
  const [scope, setScope] = useState<ScopeFilter>('all')
  const [access, setAccess] = useState<AccessFilter>('all')
  const [category, setCategory] = useState<string>('all')
  const [layout, setLayout] = useState<LayoutMode>('grid')

  const pinnedSet = useMemo(() => new Set(pinnedSlugs), [pinnedSlugs])

  const categories = useMemo(() => {
    const unique = new Set<string>()
    for (const app of apps) unique.add(appCategory(app))
    return Array.from(unique).sort()
  }, [apps])

  const hasVerifiedTag = useMemo(() => apps.some((a) => isVerifiedApp(a)), [apps])

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase()
    return apps
      .filter((app) => {
        if (scope === 'verified') {
          if (hasVerifiedTag ? !isVerifiedApp(app) : app.visibility !== 'public') return false
        }
        if (scope === 'mine') {
          if (app.owner_iss !== currentIss || app.owner_sub !== currentSub) return false
        }
        if (access === 'ready' && !app.has_access) return false
        if (access === 'locked' && (app.has_access || app.kind === 'external-mcp')) return false
        if (category !== 'all' && appCategory(app) !== category) return false
        if (!q) return true
        return (
          app.name.toLowerCase().includes(q) ||
          app.slug.toLowerCase().includes(q) ||
          app.tagline.toLowerCase().includes(q) ||
          appCategory(app).toLowerCase().includes(q) ||
          app.tags.some((t) => t.toLowerCase().includes(q))
        )
      })
      .sort((a, b) => {
        // Pinned first, then verified/public live, then alphabetical
        const pinDiff = Number(pinnedSet.has(b.slug)) - Number(pinnedSet.has(a.slug))
        if (pinDiff !== 0) return pinDiff
        const verDiff = Number(isVerifiedApp(b)) - Number(isVerifiedApp(a))
        if (verDiff !== 0) return verDiff
        return a.name.localeCompare(b.name)
      })
  }, [access, apps, category, currentIss, currentSub, hasVerifiedTag, pinnedSet, query, scope])

  const activeFilterCount =
    (scope !== 'all' ? 1 : 0) + (access !== 'all' ? 1 : 0) + (category !== 'all' ? 1 : 0)

  const resetFilters = () => {
    setScope('all')
    setAccess('all')
    setCategory('all')
  }

  return (
    <div className="space-y-6">
      {/* Header + Single Clean Toolbar */}
      <div className="space-y-4">
        <div className="flex flex-wrap items-end justify-between gap-2">
          <div>
            <h1 className="text-xl font-semibold tracking-tight">Catalog</h1>
            <p className="text-sm text-muted-foreground">
              {filtered.length} of {apps.length} {apps.length === 1 ? 'app' : 'apps'} available
            </p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2.5">
          {/* Prominent Search */}
          <div className="relative min-w-60 flex-1">
            <Search className="pointer-events-none absolute top-1/2 left-3.5 size-4 -translate-y-1/2 text-muted-foreground" />
            <Input
              type="search"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Search apps, teams, or use cases…"
              className="h-10 pl-10"
            />
          </div>

          {/* Single Compact Filter Popover */}
          <Popover>
            <PopoverTrigger
              render={
                <Button type="button" variant="outline" className="h-10 gap-2">
                  <SlidersHorizontal className="size-4" />
                  Filter
                  {activeFilterCount > 0 && (
                    <Badge variant="default" className="h-5 px-1.5 text-[11px]">
                      {activeFilterCount}
                    </Badge>
                  )}
                </Button>
              }
            />
            <PopoverContent align="end" className="w-80 space-y-4 p-4">
              <div className="flex items-center justify-between">
                <span className="text-sm font-semibold">Filter catalog</span>
                {activeFilterCount > 0 && (
                  <Button
                    type="button"
                    variant="ghost"
                    size="xs"
                    onClick={resetFilters}
                    className="text-muted-foreground"
                  >
                    Reset
                  </Button>
                )}
              </div>

              <div className="space-y-2">
                <p className="text-xs font-medium text-muted-foreground">Scope</p>
                <div className="grid grid-cols-3 gap-1.5">
                  {(
                    [
                      ['all', 'All'],
                      ['verified', 'Verified'],
                      ['mine', 'My apps'],
                    ] as const
                  ).map(([val, label]) => (
                    <Button
                      key={val}
                      type="button"
                      size="xs"
                      variant={scope === val ? 'default' : 'outline'}
                      onClick={() => setScope(val)}
                    >
                      {label}
                    </Button>
                  ))}
                </div>
              </div>

              <div className="space-y-2">
                <p className="text-xs font-medium text-muted-foreground">Access</p>
                <div className="grid grid-cols-3 gap-1.5">
                  {(
                    [
                      ['all', 'All'],
                      ['ready', 'Ready'],
                      ['locked', 'Locked'],
                    ] as const
                  ).map(([val, label]) => (
                    <Button
                      key={val}
                      type="button"
                      size="xs"
                      variant={access === val ? 'default' : 'outline'}
                      onClick={() => setAccess(val)}
                    >
                      {label}
                    </Button>
                  ))}
                </div>
              </div>

              <Separator />

              <div className="space-y-2">
                <p className="text-xs font-medium text-muted-foreground">Category</p>
                <div className="flex flex-wrap gap-1.5">
                  <Button
                    type="button"
                    size="xs"
                    variant={category === 'all' ? 'default' : 'outline'}
                    onClick={() => setCategory('all')}
                  >
                    All
                  </Button>
                  {categories.map((cat) => (
                    <Button
                      key={cat}
                      type="button"
                      size="xs"
                      variant={category === cat ? 'default' : 'outline'}
                      onClick={() => setCategory(cat)}
                    >
                      {cat}
                    </Button>
                  ))}
                </div>
              </div>
            </PopoverContent>
          </Popover>

          {/* Grid / List View Switcher */}
          <div className="inline-flex h-10 items-center rounded-xl border bg-card p-1">
            <button
              type="button"
              onClick={() => setLayout('grid')}
              aria-label="Card view"
              title="Card view"
              className={`inline-flex size-8 items-center justify-center rounded-lg transition-colors ${
                layout === 'grid'
                  ? 'bg-accent text-foreground'
                  : 'text-muted-foreground hover:text-foreground'
              }`}
            >
              <LayoutGrid className="size-4" />
            </button>
            <button
              type="button"
              onClick={() => setLayout('list')}
              aria-label="List view"
              title="List view"
              className={`inline-flex size-8 items-center justify-center rounded-lg transition-colors ${
                layout === 'list'
                  ? 'bg-accent text-foreground'
                  : 'text-muted-foreground hover:text-foreground'
              }`}
            >
              <List className="size-4" />
            </button>
          </div>
        </div>

        {/* Quiet Active Filter Chips (only shown when filters are active) */}
        {activeFilterCount > 0 && (
          <div className="flex flex-wrap items-center gap-2 text-xs">
            {scope !== 'all' && (
              <Badge variant="secondary" className="gap-1.5 pr-1.5 font-normal">
                Scope: {scope === 'verified' ? 'Verified' : 'My apps'}
                <button
                  type="button"
                  onClick={() => setScope('all')}
                  aria-label="Clear scope filter"
                  className="rounded-full p-0.5 hover:bg-background/60"
                >
                  <X className="size-3" />
                </button>
              </Badge>
            )}
            {access !== 'all' && (
              <Badge variant="secondary" className="gap-1.5 pr-1.5 font-normal">
                Access: {access === 'ready' ? 'Ready' : 'Request access'}
                <button
                  type="button"
                  onClick={() => setAccess('all')}
                  aria-label="Clear access filter"
                  className="rounded-full p-0.5 hover:bg-background/60"
                >
                  <X className="size-3" />
                </button>
              </Badge>
            )}
            {category !== 'all' && (
              <Badge variant="secondary" className="gap-1.5 pr-1.5 font-normal">
                Category: {category}
                <button
                  type="button"
                  onClick={() => setCategory('all')}
                  aria-label="Clear category filter"
                  className="rounded-full p-0.5 hover:bg-background/60"
                >
                  <X className="size-3" />
                </button>
              </Badge>
            )}
            <button
              type="button"
              onClick={resetFilters}
              className="text-xs text-muted-foreground underline-offset-4 hover:text-foreground hover:underline"
            >
              Clear all
            </button>
          </div>
        )}
      </div>

      {/* Results */}
      {filtered.length === 0 ? (
        <div className="rounded-2xl border border-dashed bg-muted/20 py-14 text-center">
          <p className="text-sm font-medium">No matching apps</p>
          <p className="mt-1 text-xs text-muted-foreground">
            Try a different search term or reset your active filters.
          </p>
          {(query || activeFilterCount > 0) && (
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="mt-4"
              onClick={() => {
                setQuery('')
                resetFilters()
              }}
            >
              Reset search &amp; filters
            </Button>
          )}
        </div>
      ) : layout === 'grid' ? (
        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          {filtered.map((app) => (
            <AppCard
              key={app.slug}
              app={app}
              pinned={pinnedSet.has(app.slug)}
              onTogglePin={onTogglePin}
              onOpen={onOpenApp}
            />
          ))}
        </div>
      ) : (
        <div className="divide-y rounded-2xl border bg-card">
          {filtered.map((app) => {
            const pinned = pinnedSet.has(app.slug)
            const isDraft = app.visibility === 'private' || app.status === 'draft'
            const isExternal = app.kind === 'external-mcp'
            const isLocked = !app.has_access && !isExternal
            return (
              <div
                key={app.slug}
                role="button"
                tabIndex={0}
                onClick={() => onOpenApp(app.slug)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault()
                    onOpenApp(app.slug)
                  }
                }}
                className="group flex items-center justify-between gap-4 px-4 py-3.5 transition-colors first:rounded-t-2xl last:rounded-b-2xl hover:bg-accent/30 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
              >
                <div className="flex min-w-0 items-center gap-3.5">
                  <div className="flex size-9 shrink-0 items-center justify-center rounded-xl border bg-muted/60 font-mono text-xs font-semibold">
                    {appInitials(app.name)}
                  </div>
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="truncate text-sm font-semibold">{app.name}</span>
                      {isDraft && (
                        <Badge variant="outline" className="h-5 px-1.5 text-[10px] font-normal">
                          Draft
                        </Badge>
                      )}
                      {isExternal && (
                        <Badge variant="secondary" className="h-5 px-1.5 text-[10px] font-normal">
                          External
                        </Badge>
                      )}
                    </div>
                    <p className="truncate text-xs text-muted-foreground">{app.tagline}</p>
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-3 text-xs text-muted-foreground">
                  <span className="hidden sm:inline">{appCategory(app)}</span>
                  {isLocked && (
                    <span className="inline-flex items-center gap-1 font-medium">
                      <Lock className="size-3" />
                      <span className="hidden md:inline">Request access</span>
                    </span>
                  )}
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation()
                      onTogglePin(app.slug)
                    }}
                    aria-label={pinned ? `Unpin ${app.name}` : `Pin ${app.name}`}
                    className={`rounded-lg p-1 ${
                      pinned
                        ? 'text-foreground'
                        : 'text-muted-foreground/50 hover:text-foreground'
                    }`}
                  >
                    <Star className={`size-4 ${pinned ? 'fill-current' : ''}`} />
                  </button>
                  <ArrowUpRight className="size-4 text-muted-foreground/60 group-hover:text-foreground" />
                </div>
              </div>
            )
          })}
        </div>
      )}
    </div>
  )
}
