import { useState } from 'react'
import { mcpCall } from '@/api/client'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import type { Development } from '@/types/hub'

const stages = {
  draft: 'Draft',
  in_review: 'In review',
  changes_requested: 'Changes requested',
  merged: 'Merged · Awaiting deployment',
  deployment_failed: 'Deployment failed',
  deployed: 'Deployed',
}

export function DevelopmentPanel({ slug, dev, isAdmin, onUpdated }: {
  slug: string
  dev: Development
  isAdmin: boolean
  onUpdated: () => Promise<void>
}) {
  const { stage, deployed_revision: version, pull_request: pr } = dev
  const [url, setUrl] = useState(stage === 'changes_requested' ? pr ?? '' : '')
  const [revision, setRevision] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  async function report(next: Development['stage']) {
    setBusy(true)
    setError('')
    try {
      await mcpCall('app_development_update', {
        slug, stage: next, pull_request: next === 'in_review' ? url.trim() : pr,
        revision: next === 'deployed' ? revision.trim() : undefined,
      })
      await onUpdated()
    } catch (e) {
      setError(e instanceof Error ? e.message : 'Could not update status')
    } finally {
      setBusy(false)
    }
  }

  return (
    <section className="space-y-3 rounded-2xl border p-4 text-sm">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="font-medium">{dev.mode === 'business' ? 'App development' : 'Service development'}</h3>
        <Badge variant={stage === 'deployment_failed' ? 'destructive' : 'secondary'}>{stages[stage]}</Badge>
      </div>
      <p className="text-muted-foreground">
        {version ? <>Last deployed commit <code title={version}>{version.slice(0, 10)}</code></> : 'No deployment recorded'}
      </p>
      {dev.connected_mcps.length > 0 && (
        <div className="flex flex-wrap items-center gap-2">
          Planned services
          {dev.connected_mcps.map(service => <Badge key={service} variant="outline">{service}</Badge>)}
        </div>
      )}
      <details>
        <summary className="cursor-pointer font-medium">Review and deployment</summary>
        <p className="my-2 text-xs text-muted-foreground">
          Record progress here after each step. This does not merge, deploy or publish your app.
        </p>
        {pr && <a className="break-all underline" href={pr} target="_blank" rel="noreferrer">{pr}</a>}
        <fieldset disabled={busy} className="mt-3 flex flex-wrap items-center gap-2">
          {['draft', 'changes_requested', 'deployed', 'deployment_failed'].includes(stage) && (
            <>
              <Input aria-label="Pull request URL" type="url" placeholder="https://…/pull/123"
                value={url} onChange={e => setUrl(e.target.value)} />
              <Button size="sm" disabled={!url.trim()} onClick={() => report('in_review')}>Submit for review</Button>
            </>
          )}
          {isAdmin && stage === 'in_review' && (
            <>
              <Button size="sm" variant="outline" onClick={() => report('changes_requested')}>Request changes</Button>
              <Button size="sm" onClick={() => report('merged')}>Mark as merged</Button>
            </>
          )}
          {isAdmin && ['merged', 'deployment_failed'].includes(stage) && (
            <>
              <Input aria-label="Deployed commit" placeholder="Full deployed commit hash"
                value={revision} onChange={e => setRevision(e.target.value)} />
              <Button size="sm" disabled={!revision.trim()} onClick={() => report('deployed')}>Record deployment</Button>
              {stage === 'merged' && (
                <Button size="sm" variant="outline" onClick={() => report('deployment_failed')}>Record failure</Button>
              )}
            </>
          )}
        </fieldset>
        {error && <p role="alert" className="mt-2 text-destructive">{error}</p>}
      </details>
    </section>
  )
}
