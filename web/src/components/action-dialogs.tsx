import React, { useState } from 'react'
import { mcpCall } from '@/api/client'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Field, FieldLabel } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Textarea } from '@/components/ui/textarea'
import type { AppRecord, AppSummary, Bundle } from '@/types/hub'
import { CopyButton } from './shared'

export function RequestAccessDialog({
  app,
  onClose,
  onSubmitted,
}: {
  app: AppSummary | null
  onClose: () => void
  onSubmitted: () => Promise<void>
}) {
  const roles = app && app.roles.length > 0 ? app.roles : ['viewer', 'editor']
  const [selectedRole, setSelectedRole] = useState('')
  const [reason, setReason] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  const activeRole = selectedRole && roles.includes(selectedRole) ? selectedRole : roles[0]

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    if (!app) return
    setBusy(true)
    setError('')
    try {
      await mcpCall('access_request_create', {
        app_slug: app.slug,
        requested_role: activeRole,
        reason,
      })
      setReason('')
      setSelectedRole('')
      await onSubmitted()
      onClose()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Request failed')
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog
      open={Boolean(app)}
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>Request access to {app?.name}</DialogTitle>
          <DialogDescription>
            The app owner or a Hub admin will review your request. Once approved, access applies
            immediately across web apps and AI clients.
          </DialogDescription>
        </DialogHeader>

        <form onSubmit={submit} className="space-y-4">
          <Field className="gap-1.5">
            <FieldLabel htmlFor="req-role">Role</FieldLabel>
            <Select
              value={activeRole}
              onValueChange={(v) => {
                if (typeof v === 'string') setSelectedRole(v)
              }}
            >
              <SelectTrigger id="req-role" className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {roles.map((r) => (
                  <SelectItem key={r} value={r}>
                    {r}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </Field>

          <Field className="gap-1.5">
            <FieldLabel htmlFor="req-reason">Why do you need access?</FieldLabel>
            <Textarea
              id="req-reason"
              value={reason}
              onChange={(e) => setReason(e.target.value)}
              rows={3}
              required
              placeholder="e.g. Checking weekly warehouse stock for Q1 campaign planning…"
            />
          </Field>

          {error && (
            <Alert variant="destructive">
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}

          <DialogFooter>
            <Button type="button" variant="outline" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" disabled={busy}>
              {busy ? 'Sending…' : 'Send Request'}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}

export function EditAppDialog({
  app,
  onClose,
  onSaved,
}: {
  app: AppRecord | null
  onClose: () => void
  onSaved: () => Promise<void>
}) {
  const [name, setName] = useState(app?.name ?? '')
  const [tagline, setTagline] = useState(app?.tagline ?? '')
  const [url, setUrl] = useState(app?.url ?? '')
  const [healthUrl, setHealthUrl] = useState(app?.health_url ?? '')
  const [mcpResource, setMcpResource] = useState(app?.mcp_resource ?? '')
  const [repoUrl, setRepoUrl] = useState(app?.repo_url ?? '')
  const [rolesText, setRolesText] = useState((app?.roles ?? []).join(', '))
  const [tagsText, setTagsText] = useState((app?.tags ?? []).join(', '))
  const [usageMd, setUsageMd] = useState(app?.usage_md ?? '')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  if (!app) return null

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError('')
    try {
      await mcpCall('app_upsert', {
        slug: app.slug,
        name: name.trim(),
        tagline: tagline.trim(),
        kind: app.kind,
        url: url.trim(),
        health_url: healthUrl.trim(),
        mcp_resource: mcpResource.trim(),
        repo_url: repoUrl.trim(),
        usage_md: usageMd,
        roles: rolesText
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean),
        tags: tagsText
          .split(',')
          .map((s) => s.trim())
          .filter(Boolean),
      })
      await onSaved()
      onClose()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Save failed')
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog
      open={Boolean(app)}
      onOpenChange={(open) => {
        if (!open) onClose()
      }}
    >
      <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>Edit {app.name}</DialogTitle>
          <DialogDescription>
            Update catalog metadata, endpoints, roles, and usage instructions.
          </DialogDescription>
        </DialogHeader>

        <form onSubmit={submit} className="space-y-4">
          <div className="grid gap-3 sm:grid-cols-2">
            <Field className="gap-1.5">
              <FieldLabel htmlFor="edit-name">Name</FieldLabel>
              <Input
                id="edit-name"
                value={name}
                onChange={(e) => setName(e.target.value)}
                required
              />
            </Field>
            <Field className="gap-1.5">
              <FieldLabel htmlFor="edit-url">App / Web URL</FieldLabel>
              <Input
                id="edit-url"
                value={url}
                onChange={(e) => setUrl(e.target.value)}
                placeholder="https://…"
              />
            </Field>
          </div>

          <Field className="gap-1.5">
            <FieldLabel htmlFor="edit-tagline">Tagline</FieldLabel>
            <Input
              id="edit-tagline"
              value={tagline}
              onChange={(e) => setTagline(e.target.value)}
            />
          </Field>

          <div className="grid gap-3 sm:grid-cols-2">
            <Field className="gap-1.5">
              <FieldLabel htmlFor="edit-mcp">MCP Endpoint</FieldLabel>
              <Input
                id="edit-mcp"
                value={mcpResource}
                onChange={(e) => setMcpResource(e.target.value)}
                placeholder="https://…/mcp"
              />
            </Field>
            <Field className="gap-1.5">
              <FieldLabel htmlFor="edit-health">Health URL</FieldLabel>
              <Input
                id="edit-health"
                value={healthUrl}
                onChange={(e) => setHealthUrl(e.target.value)}
                placeholder="https://…/health"
              />
            </Field>
          </div>

          <div className="grid gap-3 sm:grid-cols-2">
            <Field className="gap-1.5">
              <FieldLabel htmlFor="edit-roles">Roles (comma-separated)</FieldLabel>
              <Input
                id="edit-roles"
                value={rolesText}
                onChange={(e) => setRolesText(e.target.value)}
              />
            </Field>
            <Field className="gap-1.5">
              <FieldLabel htmlFor="edit-tags">Tags (comma-separated)</FieldLabel>
              <Input
                id="edit-tags"
                value={tagsText}
                onChange={(e) => setTagsText(e.target.value)}
              />
            </Field>
          </div>

          <Field className="gap-1.5">
            <FieldLabel htmlFor="edit-repo">Repository URL</FieldLabel>
            <Input
              id="edit-repo"
              value={repoUrl}
              onChange={(e) => setRepoUrl(e.target.value)}
              placeholder="https://…"
            />
          </Field>

          <Field className="gap-1.5">
            <FieldLabel htmlFor="edit-usage">Usage &amp; Example Prompts (Markdown)</FieldLabel>
            <Textarea
              id="edit-usage"
              rows={5}
              value={usageMd}
              onChange={(e) => setUsageMd(e.target.value)}
              className="font-mono text-xs"
            />
          </Field>

          {error && (
            <Alert variant="destructive">
              <AlertDescription>{error}</AlertDescription>
            </Alert>
          )}

          <DialogFooter>
            <Button type="button" variant="outline" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" disabled={busy}>
              {busy ? 'Saving…' : 'Save Changes'}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}

export function CreateInviteDialog({
  open,
  bundles,
  onOpenChange,
  onCreated,
}: {
  open: boolean
  bundles: Bundle[]
  onOpenChange: (open: boolean) => void
  onCreated: () => Promise<void>
}) {
  const [role, setRole] = useState<'editor' | 'admin'>('editor')
  const [label, setLabel] = useState('')
  const [selectedBundles, setSelectedBundles] = useState<string[]>([])
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [created, setCreated] = useState<{ token: string; invite_url: string } | null>(null)

  const toggleBundle = (slug: string) => {
    setSelectedBundles((cur) =>
      cur.includes(slug) ? cur.filter((x) => x !== slug) : [...cur, slug],
    )
  }

  const resetAndClose = () => {
    setCreated(null)
    setError('')
    setLabel('')
    setSelectedBundles([])
    setRole('editor')
    onOpenChange(false)
  }

  const submit = async (e: React.FormEvent) => {
    e.preventDefault()
    setBusy(true)
    setError('')
    try {
      const res = await mcpCall<{ token: string; invite_url?: string }>('invite_create', {
        role,
        label: label.trim(),
        bundles: selectedBundles,
      })
      const inviteUrl =
        res.invite_url || `${window.location.origin}/?invite=${encodeURIComponent(res.token)}`
      setCreated({ token: res.token, invite_url: inviteUrl })
      await onCreated()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to create invite')
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) resetAndClose()
        else onOpenChange(true)
      }}
    >
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>Create One-Time Invite</DialogTitle>
          <DialogDescription>
            Zero-PII onboarding link: hashed on the server, expires in 24 hours, valid once.
          </DialogDescription>
        </DialogHeader>

        {created ? (
          <div className="space-y-4">
            <div className="flex items-center justify-between gap-2 rounded-xl border bg-muted/40 p-3">
              <code className="truncate font-mono text-xs">{created.invite_url}</code>
              <CopyButton value={created.invite_url} label="Copy Link" variant="default" />
            </div>
            <DialogFooter>
              <Button type="button" onClick={resetAndClose}>
                Done
              </Button>
            </DialogFooter>
          </div>
        ) : (
          <form onSubmit={submit} className="space-y-4">
            <Field className="gap-1.5">
              <FieldLabel htmlFor="inv-label">Teammate label</FieldLabel>
              <Input
                id="inv-label"
                value={label}
                onChange={(e) => setLabel(e.target.value)}
                placeholder="e.g. Sarah (Marketing)"
                required
              />
            </Field>

            <Field className="gap-1.5">
              <FieldLabel htmlFor="inv-role">Hub Role</FieldLabel>
              <Select
                value={role}
                onValueChange={(v) => {
                  if (v === 'editor' || v === 'admin') setRole(v)
                }}
              >
                <SelectTrigger id="inv-role" className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="editor">Member (editor)</SelectItem>
                  <SelectItem value="admin">Hub Admin (admin)</SelectItem>
                </SelectContent>
              </Select>
            </Field>

            {bundles.length > 0 && (
              <div className="space-y-2">
                <span className="text-xs font-medium text-muted-foreground">
                  Pre-assign Role Bundles
                </span>
                <div className="space-y-1.5">
                  {bundles.map((b) => {
                    const id = `inv-bundle-${b.slug}`
                    return (
                      <label
                        key={b.slug}
                        htmlFor={id}
                        className="flex cursor-pointer items-center gap-2.5 rounded-xl border px-3 py-2 text-xs hover:bg-muted/40"
                      >
                        <Checkbox
                          id={id}
                          checked={selectedBundles.includes(b.slug)}
                          onCheckedChange={() => toggleBundle(b.slug)}
                        />
                        <span className="font-medium">{b.name}</span>
                        <span className="text-muted-foreground">({b.apps.length} apps)</span>
                      </label>
                    )
                  })}
                </div>
              </div>
            )}

            {error && (
              <Alert variant="destructive">
                <AlertDescription>{error}</AlertDescription>
              </Alert>
            )}

            <DialogFooter>
              <Button type="button" variant="outline" onClick={resetAndClose}>
                Cancel
              </Button>
              <Button type="submit" disabled={busy}>
                {busy ? 'Creating…' : 'Create Invite'}
              </Button>
            </DialogFooter>
          </form>
        )}
      </DialogContent>
    </Dialog>
  )
}

export function TransferDialog({ app, issuer, onClose, onTransferred }: {
  app: AppRecord
  issuer: string
  onClose: () => void
  onTransferred: () => Promise<void>
}) {
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)

  const submit = async (e: React.FormEvent<HTMLFormElement>) => {
    e.preventDefault()
    const fields = new FormData(e.currentTarget)
    setBusy(true)
    try {
      await mcpCall('app_transfer_ownership', {
        slug: app.slug,
        iss: String(fields.get('iss')).trim(),
        sub: String(fields.get('sub')).trim(),
      })
      await onTransferred()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Transfer failed')
      setBusy(false)
    }
  }

  return (
    <Dialog open onOpenChange={(open) => { if (!open && !busy) onClose() }}>
      <DialogContent className="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>Transfer ownership of {app.name}</DialogTitle>
          <DialogDescription>
            Ask the new owner for the ID and issuer in their Account menu.
            {app.kind === 'external-mcp'
              ? ' Access at the external provider stays unchanged.'
              : ' App admin rights move to the new owner. Separate grants and team access stay in place.'}
          </DialogDescription>
        </DialogHeader>
        <form className="space-y-4" onSubmit={submit}>
          <Field>
            <FieldLabel htmlFor="owner-sub">New owner ID</FieldLabel>
            <Input required id="owner-sub" name="sub" autoComplete="off" />
          </Field>
          <Field>
            <FieldLabel htmlFor="owner-iss">Issuer</FieldLabel>
            <Input required id="owner-iss" name="iss" type="url" defaultValue={issuer} />
          </Field>
          {error && <Alert variant="destructive"><AlertDescription>{error}</AlertDescription></Alert>}
          <DialogFooter>
            <Button type="button" variant="outline" onClick={onClose} disabled={busy}>Cancel</Button>
            <Button type="submit" disabled={busy}>Transfer ownership</Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  )
}
