import React, { useMemo, useState } from 'react'
import {
  ArrowLeft,
  Check,
  CheckCircle2,
  Link2,
  Plus,
  Search,
  Sparkles,
  Terminal,
  X,
} from 'lucide-react'
import { mcpCall } from '@/api/client'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Checkbox } from '@/components/ui/checkbox'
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
  apps,
  onBack,
  onCreated,
  onOpenApp,
}: {
  apps: AppSummary[]
  onBack: () => void
  onCreated: () => Promise<void>
  onOpenApp: (slug: string) => void
}) {
  const [name, setName] = useState('')
  const [description, setDescription] = useState('')
  const [connectedMcps, setConnectedMcps] = useState<string[]>([])
  const [registerDraft, setRegisterDraft] = useState(true)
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
        components: ['mcp', 'internal-app'],
        connected_mcps: connectedMcps,
        register_draft: registerDraft,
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
          Describe what your tool should do and we’ll generate a ready-to-paste prompt for Claude
          Code. Every new app automatically includes an <strong>MCP service</strong> and a{' '}
          <strong>web app</strong>, starting with a clean overview page, company sign-in, and
          Claude install instructions.
        </p>
      </div>

      {!result ? (
        <>
          <Alert>
            <Sparkles className="size-4" />
            <AlertTitle>Prefer to stay in Claude?</AlertTitle>
            <AlertDescription>
              Once the Hub is connected to Claude Code, you can skip this form and simply ask
              Claude:{' '}
              <span className="font-mono text-foreground">
                “Create a new Hub app called Campaign Briefing…”
              </span>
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
                  <FieldDescription>
                    Need inspiration? Try an example:
                  </FieldDescription>
                  <div className="flex flex-wrap gap-1.5 pt-1">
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

                {/* Optional Connected Services (compact button + chips) */}
                {connectableMcps.length > 0 && (
                  <div className="space-y-2.5 rounded-2xl border bg-muted/25 p-4">
                    <div className="flex flex-wrap items-center justify-between gap-3">
                      <div className="space-y-0.5">
                        <p className="text-sm font-medium">
                          Connect existing company services{' '}
                          <span className="font-normal text-muted-foreground">(optional)</span>
                        </p>
                        <p className="text-xs text-muted-foreground">
                          Let your new app read or combine data from approved internal MCP services.
                        </p>
                      </div>
                      <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        onClick={() => setPickerOpen(true)}
                      >
                        <Plus className="size-3.5" />
                        {connectedMcps.length > 0 ? 'Edit services' : 'Connect services'}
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

                <label className="flex cursor-pointer items-start gap-2.5 text-sm">
                  <Checkbox
                    checked={registerDraft}
                    onCheckedChange={(checked) => setRegisterDraft(Boolean(checked))}
                    className="mt-0.5"
                  />
                  <span className="space-y-0.5">
                    <span className="block font-medium">Reserve private draft in the catalog</span>
                    <span className="block text-xs text-muted-foreground">
                      You own the app and get admin rights. A Hub admin can activate it privately or publish it for your team.
                    </span>
                  </span>
                </label>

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
                    <Terminal className="size-4" />
                    {busy ? 'Generating…' : 'Generate Starter Prompt'}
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
                  Includes company auth, MCP setup, and landing page defaults.
                </p>
              </div>
              <div>
                <p className="font-semibold text-foreground">2. Paste in Claude Code</p>
                <p className="mt-0.5 text-muted-foreground">
                  Claude scaffolds, tests, and prepares your app locally.
                </p>
              </div>
              <div>
                <p className="font-semibold text-foreground">3. Publish when ready</p>
                <p className="mt-0.5 text-muted-foreground">
                  Share with your team or request org-wide verification in the Hub.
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
            <DialogTitle>Connect existing services</DialogTitle>
            <DialogDescription>
              Select approved MCP services your new app should talk to. Calls always go through{' '}
              <code className="font-mono">/mcp</code> with user permissions.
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
