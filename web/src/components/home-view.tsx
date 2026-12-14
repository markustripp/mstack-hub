import { ArrowRight, Globe, Plus, Sparkles, Terminal } from 'lucide-react'
import { Button } from '@/components/ui/button'
import type { AppSummary, HubConfig } from '@/types/hub'
import { AppCard } from './shared'

export function HomeView({
  config,
  apps,
  pinnedSlugs,
  onTogglePin,
  onOpenApp,
  onOpenCatalog,
  onOpenConnectAi,
  onOpenCreateApp,
}: {
  config: HubConfig
  apps: AppSummary[]
  pinnedSlugs: string[]
  onTogglePin: (slug: string) => void
  onOpenApp: (slug: string) => void
  onOpenCatalog: () => void
  onOpenConnectAi: () => void
  onOpenCreateApp: () => void
}) {
  const pinnedSet = new Set(pinnedSlugs)
  const favoriteApps = apps.filter((a) => pinnedSet.has(a.slug))
  const fallbackApps = apps
    .filter((a) => a.has_access && a.visibility === 'public' && a.status === 'live')
    .slice(0, 6)
  const featuredApps = favoriteApps.length > 0 ? favoriteApps.slice(0, 6) : fallbackApps
  const showingFavorites = favoriteApps.length > 0

  return (
    <div className="space-y-12">
      {/* Simple, Open Hero (no card box) */}
      <section className="border-b pt-4 pb-10">
        <div className="max-w-3xl space-y-4">
          <p className="text-xs font-medium tracking-wide text-muted-foreground uppercase">
            {config.hero_eyebrow}
          </p>
          <h1 className="text-3xl font-semibold tracking-tight text-balance text-foreground sm:text-4xl">
            {config.hero_title}
          </h1>
          <p className="max-w-xl text-base leading-relaxed text-pretty text-muted-foreground">
            {config.hero_subtitle}
          </p>
          <div className="flex flex-wrap items-center gap-3 pt-2">
            <Button type="button" size="lg" onClick={onOpenCreateApp}>
              <Plus className="size-4" />
              Create an App
            </Button>
            <Button type="button" size="lg" variant="outline" onClick={onOpenCatalog}>
              Browse Catalog
              <ArrowRight className="size-4" />
            </Button>
          </div>
        </div>
      </section>

      {/* Favorites / Recommended */}
      <section className="space-y-4">
        <div className="flex items-end justify-between gap-4">
          <div>
            <h2 className="text-base font-semibold tracking-tight">
              {showingFavorites ? 'Your Favorites' : 'Ready for you'}
            </h2>
            <p className="text-sm text-muted-foreground">
              {showingFavorites
                ? 'Quick access to your starred tools. Star any app in the catalog to pin it here.'
                : 'Apps included in your team bundles. Star your daily tools to pin them here.'}
            </p>
          </div>
          <Button type="button" variant="ghost" size="sm" onClick={onOpenCatalog}>
            All {apps.length} apps
            <ArrowRight className="size-3.5" />
          </Button>
        </div>

        {featuredApps.length === 0 ? (
          <div className="rounded-2xl border border-dashed bg-muted/20 p-10 text-center text-sm text-muted-foreground">
            No apps assigned yet. Browse the catalog to explore company tools or request access.
          </div>
        ) : (
          <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
            {featuredApps.map((app) => (
              <AppCard
                key={app.slug}
                app={app}
                pinned={pinnedSet.has(app.slug)}
                onTogglePin={onTogglePin}
                onOpen={onOpenApp}
              />
            ))}
          </div>
        )}
      </section>

      {/* Clean How It Works Guide */}
      <section className="space-y-4">
        <div>
          <h2 className="text-base font-semibold tracking-tight">How it works</h2>
          <p className="text-sm text-muted-foreground">
            Three ways to work with internal apps. Pick what fits your task.
          </p>
        </div>

        <div className="grid gap-4 md:grid-cols-3">
          <div className="flex flex-col justify-between gap-4 rounded-2xl border bg-card p-5">
            <div className="space-y-2.5">
              <div className="flex size-9 items-center justify-center rounded-xl bg-muted text-foreground">
                <Globe className="size-4" />
              </div>
              <h3 className="text-sm font-semibold">1. Use directly in your browser</h3>
              <p className="text-sm leading-relaxed text-muted-foreground">
                Open any app from the catalog and sign in with your company account. Even simple
                data tools come with a clean web page and setup info.
              </p>
            </div>
            <div>
              <Button
                type="button"
                variant="link"
                size="sm"
                className="h-auto p-0"
                onClick={onOpenCatalog}
              >
                Explore catalog
                <ArrowRight className="size-3.5" />
              </Button>
            </div>
          </div>

          <div className="flex flex-col justify-between gap-4 rounded-2xl border bg-card p-5">
            <div className="space-y-2.5">
              <div className="flex size-9 items-center justify-center rounded-xl bg-muted text-foreground">
                <Terminal className="size-4" />
              </div>
              <h3 className="text-sm font-semibold">2. Add to Claude</h3>
              <p className="text-sm leading-relaxed text-muted-foreground">
                Connect any app directly to Claude and use it right inside your chat, with no
                separate web interface needed.
              </p>
            </div>
            <div>
              <Button
                type="button"
                variant="link"
                size="sm"
                className="h-auto p-0"
                onClick={onOpenConnectAi}
              >
                Add to Claude
                <ArrowRight className="size-3.5" />
              </Button>
            </div>
          </div>

          <div className="flex flex-col justify-between gap-4 rounded-2xl border bg-card p-5">
            <div className="space-y-2.5">
              <div className="flex size-9 items-center justify-center rounded-xl bg-muted text-foreground">
                <Sparkles className="size-4" />
              </div>
              <h3 className="text-sm font-semibold">3. Build a new app (here or in Claude)</h3>
              <p className="text-sm leading-relaxed text-muted-foreground">
                Use <strong>Create an App</strong> for a guided starter prompt, or skip this
                dashboard completely and ask Claude directly to create a new Hub app for you.
              </p>
            </div>
            <div>
              <Button
                type="button"
                variant="link"
                size="sm"
                className="h-auto p-0"
                onClick={onOpenCreateApp}
              >
                Create an app
                <ArrowRight className="size-3.5" />
              </Button>
            </div>
          </div>
        </div>
      </section>
    </div>
  )
}
