import React, { useMemo, useState } from 'react'
import {
  ArrowLeft,
  Check,
  CheckCircle2,
  Link2,
  Plus,
  Search,
  Sparkles,
  X,
} from 'lucide-react'
import { mcpCall } from '@/api/client'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Switch } from '@/components/ui/switch'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Field, FieldDescription, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import type { AppSummary, CreateAppPromptResult } from '@/types/hub'
import { appCategory, appInitials, CopyButton } from './shared'

const EXAMPLE_IDEAS = [
  {
    name: 'Campaign Briefing',
    description:
      'Collects structured marketing campaign briefs, tracks deliverables, and lets Claude summarize open tasks for the team.',
  },
  {
    name: 'Client Onboarding Checklist',
    description:
      'Tracks onboarding steps for new clients, flags missing assets, and shows current status per project owner.',
  },
  {
    name: 'Meeting Notes & Actions',
    description:
      'Stores short team meeting summaries and action items so everyone can search past decisions in the browser or via Claude.',
  },
] as const

export function CreateAppView({
  canCreateInfrastructure,
  apps,
  onBack,
  onCreated,
  onOpenApp,
}: {
  canCreateInfrastructure: boolean
  apps: AppSummary[]
  onBack: () => void
  onCreated: () => Promise<void>
  onOpenApp: (slug: string) => void
}) {
  const [infrastructure, setInfrastructure] = useState(false)
  const [name, setName] = useState('')
  const [description, setDescription] = useState('')
  const [connectedMcps, setConnectedMcps] = useState<string[]>([])
  const [pickerOpen, setPickerOpen] = useState(false)
  const [pickerQuery, setPickerQuery] = useState('')
  const [pickerCategory, setPickerCategory] = useState('all')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [result, setResult] = useState<CreateAppPromptResult | null>(null)

  const connectableMcps = useMemo(
    () =>
      apps
        .filter((a) => (a.kind === 'mcp' || a.kind === 'external-mcp') && Boolean(a.mcp_resource) && a.status === 'live')
        .sort((a, b) => a.name.localeCompare(b.name)),
    [apps],
  )

  const pickerCategories = useMemo(() => {
    const set = new Set<string>()
    for (const app of connectableMcps) set.add(appCategory(app))
    return Array.from(set).sort()
  }, [connectableMcps])

  const filteredConnectable = useMemo(() => {
    const q = pickerQuery.trim().toLowerCase()
    return connectableMcps.filter((app) => {
      if (pickerCategory !== 'all' && appCategory(app) !== pickerCategory) return false
      if (!q) return true
      return (
        app.name.toLowerCase().includes(q) ||
        app.tagline.toLowerCase().includes(q) ||
        appCategory(app).toLowerCase().includes(q)
      )
    })
  }, [connectableMcps, pickerCategory, pickerQuery])

  const toggleMcp = (slug: string) => {
    setConnectedMcps((prev) =>
      prev.includes(slug) ? prev.filter((s) => s !== slug) : [...prev, slug],
    )
  }

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!name.trim() || !description.trim()) return
    setBusy(true)
    setError('')
    try {
      const res = await mcpCall<CreateAppPromptResult>('create_app_prompt', {
        name: name.trim(),
        description: description.trim(),
        mode: canCreateInfrastructure && infrastructure ? 'infrastructure' : 'business',
        connected_mcps: connectedMcps,
      })
      setResult(res)
      if (res.registered_draft) {
        await onCreated()
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to generate starter prompt.')
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="mx-auto max-w-2xl space-y-6">
      <Button type="button" variant="ghost" size="sm" onClick={onBack} className="-ml-2">
        <ArrowLeft className="size-4" />
        Back
      </Button>

      <div className="space-y-2">
        <h1 className="text-2xl font-semibold tracking-tight">Create a new app</h1>
        <p className="text-sm leading-relaxed text-muted-foreground">
          Describe your app and copy the prompt into Claude Code or Codex. Your app starts as a private draft.
        </p>
      </div>

      {!result ? (
        <>
          <Alert>
            <Sparkles className="size-4" />
            <AlertTitle>Already connected to the Hub?</AlertTitle>
            <AlertDescription>
              Ask Claude Code or Codex to “Create a prototype for campaign briefings.”
            </AlertDescription>
          </Alert>
          <Card>
            <CardContent className="pt-6">
              <form onSubmit={submit} className="space-y-6">
                <Field>
                  <FieldLabel htmlFor="new-app-name">App name</FieldLabel>
                  <Input
                    id="new-app-name"
                    type="text"
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                    placeholder="e.g. Campaign Briefing"
                    required
                  />
                </Field>

                <Field>
                  <FieldLabel htmlFor="new-app-desc">What should it do?</FieldLabel>
                  <Textarea
                    id="new-app-desc"
                    rows={4}
                    value={description}
                    onChange={(e) => setDescription(e.target.value)}
                    placeholder="Describe the problem it solves, who uses it, and what data or actions it needs…"
                    required
                  />
                  <div className="flex flex-wrap gap-1.5 pt-1">
                    <FieldDescription className="w-full">Try an example</FieldDescription>
                    {EXAMPLE_IDEAS.map((idea) => (
                      <Button
                        key={idea.name}
                        type="button"
                        size="xs"
                        variant="outline"
                        onClick={() => {
                          setName(idea.name)
                          setDescription(idea.description)
                        }}
                      >
                        <Sparkles className="size-3 text-muted-foreground" />
                        {idea.name}
                      </Button>
                    ))}
                  </div>
                </Field>

                {connectableMcps.length > 0 && (
                  <div className="space-y-2.5 rounded-2xl border bg-muted/25 p-4">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <div className="space-y-0.5">
                        <p className="text-sm font-medium">
                          Services to use{' '}
                          <span className="font-normal text-muted-foreground">(optional)</span>
                        </p>
                        <p className="text-xs text-muted-foreground">
                          Selecting a service does not grant access.
                        </p>
                      </div>
                      <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => setPickerOpen(true)}
                      >
                        <Plus className="size-3.5" />
                        {connectedMcps.length > 0 ? 'Edit services' : 'Select services'}
                      </Button>
                    </div>

                    {connectedMcps.length > 0 && (
                      <div className="flex flex-wrap gap-1.5 pt-1">
                        {connectedMcps.map((slug) => {
                          const app = connectableMcps.find((a) => a.slug === slug)
                          return (
                            <Badge
                              key={slug}
                              variant="secondary"
                              className="gap-1.5 py-1 pr-1.5 pl-2.5 text-xs font-normal"
                            >
                              <Link2 className="size-3 text-muted-foreground" />
                              {app?.name ?? slug}
                              <button
                                type="button"
                                onClick={() => toggleMcp(slug)}
                                aria-label={`Remove ${app?.name ?? slug}`}
                                className="rounded-full p-0.5 hover:bg-background/60"
                              >
                                <X className="size-3" />
                              </button>
                            </Badge>
                          )
                        })}
                      </div>
                    )}
                  </div>
                )}

                {canCreateInfrastructure && (
                  <label className="flex cursor-pointer items-center gap-2 text-sm font-medium">
                    <Switch
                      checked={infrastructure}
                      disabled={busy}
                      onCheckedChange={(checked) => setInfrastructure(checked === true)}
                    />
                    Infrastructure App
                  </label>
                )}

                {error && (
                  <Alert variant="destructive">
                    <AlertDescription>{error}</AlertDescription>
                  </Alert>
                )}

                <div className="flex flex-wrap items-center justify-end gap-2 pt-2">
                  <Button type="button" variant="ghost" onClick={onBack}>
                    Cancel
                  </Button>
                  <Button
                    type="submit"
                    disabled={busy || !name.trim() || !description.trim()}
                  >
                    {busy ? 'Generating…' : 'Create prompt'}
                  </Button>
                </div>
              </form>
            </CardContent>
          </Card>
        </>
      ) : (
        <Card>
          <CardContent className="space-y-5 pt-6">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="flex items-center gap-2 text-sm font-medium text-emerald-600 dark:text-emerald-400">
                <CheckCircle2 className="size-4" />
                {result.registered_draft
                  ? `Private draft “${name.trim()}” reserved in catalog`
                  : 'Starter prompt ready'}
              </div>
              <CopyButton value={result.prompt} label="Copy Prompt" variant="default" />
            </div>

            <pre className="max-h-96 overflow-auto rounded-2xl border bg-muted/40 p-4 font-mono text-xs leading-relaxed whitespace-pre-wrap">
              {result.prompt}
            </pre>

            <div className="grid gap-3 rounded-2xl border bg-muted/20 p-4 text-xs sm:grid-cols-3">
              <div>
                <p className="font-semibold text-foreground">1. Copy prompt</p>
                <p className="mt-0.5 text-muted-foreground">
                  Use the prompt above to start locally.
                </p>
              </div>
              <div>
                <p className="font-semibold text-foreground">2. Use Claude Code or Codex</p>
                <p className="mt-0.5 text-muted-foreground">
                  Try the app and refine it.
                </p>
              </div>
              <div>
                <p className="font-semibold text-foreground">3. Submit for review</p>
                <p className="mt-0.5 text-muted-foreground">
                  Ask your agent to prepare the full app and open a pull request when ready.
                </p>
              </div>
            </div>

            <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
              <Button
                type="button"
                variant="ghost"
                size="sm"
                onClick={() => {
                  setResult(null)
                  setInfrastructure(false)
                  setName('')
                  setDescription('')
                  setConnectedMcps([])
                }}
              >
                Create another app
              </Button>
              <div className="flex items-center gap-2">
                {result.registered_draft && (
                  <Button
                    type="button"
                    variant="outline"
                    size="sm"
                    onClick={() => onOpenApp(result.slug)}
                  >
                    Open Draft
                  </Button>
                )}
                <Button type="button" size="sm" onClick={onBack}>
                  Done
                </Button>
              </div>
            </div>
          </CardContent>
        </Card>
      )}

      {/* Searchable MCP Service Picker Dialog */}
      <Dialog open={pickerOpen} onOpenChange={setPickerOpen}>
        <DialogContent className="sm:max-w-lg">
          <DialogHeader>
            <DialogTitle>Select services</DialogTitle>
            <DialogDescription>
              You can request access separately.
            </DialogDescription>
          </DialogHeader>

          <div className="space-y-3">
            <div className="relative">
              <Search className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
              <Input
                type="search"
                value={pickerQuery}
                onChange={(e) => setPickerQuery(e.target.value)}
                placeholder="Search services…"
                className="pl-9"
              />
            </div>

            <div className="flex flex-wrap gap-1.5">
              <Button
                type="button"
                size="xs"
                variant={pickerCategory === 'all' ? 'default' : 'outline'}
                onClick={() => setPickerCategory('all')}
              >
                All
              </Button>
              {pickerCategories.map((cat) => (
                <Button
                  key={cat}
                  type="button"
                  size="xs"
                  variant={pickerCategory === cat ? 'default' : 'outline'}
                  onClick={() => setPickerCategory(cat)}
                >
                  {cat}
                </Button>
              ))}
            </div>

            <div className="max-h-72 space-y-1.5 overflow-y-auto pr-1">
              {filteredConnectable.length === 0 ? (
                <p className="py-8 text-center text-xs text-muted-foreground">
                  No matching services found.
                </p>
              ) : (
                filteredConnectable.map((app) => {
                  const selected = connectedMcps.includes(app.slug)
                  return (
                    <button
                      key={app.slug}
                      type="button"
                      aria-pressed={selected}
                      onClick={() => toggleMcp(app.slug)}
                      className={`flex w-full items-center justify-between gap-3 rounded-2xl border px-3.5 py-2.5 text-left transition-colors ${
                        selected
                          ? 'border-foreground/30 bg-accent/50'
                          : 'border-border hover:bg-accent/25'
                      }`}
                    >
                      <div className="flex min-w-0 items-center gap-3">
                        <div className="flex size-8 shrink-0 items-center justify-center rounded-lg border bg-muted/60 font-mono text-[11px] font-semibold">
                          {appInitials(app.name)}
                        </div>
                        <div className="min-w-0">
                          <div className="flex items-center gap-2">
                            <span className="truncate text-sm font-medium">{app.name}</span>
                            <span className="text-[11px] text-muted-foreground">
                              {appCategory(app)}
                            </span>
                          </div>
                          <p className="truncate text-xs text-muted-foreground">{app.tagline}</p>
                        </div>
                      </div>
                      <div
                        className={`flex size-5 shrink-0 items-center justify-center rounded-full border ${
                          selected
                            ? 'border-primary bg-primary text-primary-foreground'
                            : 'border-muted-foreground/30'
                        }`}
                      >
                        {selected && <Check className="size-3" />}
                      </div>
                    </button>
                  )
                })
              )}
            </div>
          </div>

          <DialogFooter>
            <span className="mr-auto text-xs text-muted-foreground">
              {connectedMcps.length} selected
            </span>
            <Button type="button" onClick={() => setPickerOpen(false)}>
              Done
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}
