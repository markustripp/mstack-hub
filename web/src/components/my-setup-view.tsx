import { useState } from 'react'
import { ExternalLink, Terminal } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import { Tabs, TabsList, TabsTrigger } from '@/components/ui/tabs'
import type { MySetupResult } from '@/types/hub'
import { CopyButton } from './shared'

type ClientChoice = 'claude_desktop' | 'claude_code' | 'codex' | 'opencode'

export function MySetupView({
  setup,
  onOpenApp,
}: {
  setup: MySetupResult
  onOpenApp: (slug: string) => void
}) {
  const [client, setClient] = useState<ClientChoice>('claude_desktop')

  const mcpEntries = setup.accessible_apps.filter((a) => a.install_commands !== null)
  const webEntries = setup.accessible_apps.filter((a) => a.install_commands === null)

  const allCommands = mcpEntries
    .map((e) => e.install_commands?.[client])
    .filter((x): x is string => Boolean(x))
    .join('\n')

  return (
    <div className="space-y-6">
      <div className="max-w-2xl space-y-2">
        <h1 className="text-2xl font-semibold tracking-tight">Add to Claude</h1>
        <p className="text-sm leading-relaxed text-muted-foreground">
          You can connect any app here directly to Claude and use it right inside your chat, with no
          need to open a separate web page. Using the web app in your browser is always there as an
          option, too.
        </p>
      </div>

      <Card>
        <CardHeader>
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="space-y-1">
              <CardTitle className="text-base">Your available apps</CardTitle>
              <CardDescription>
                {client === 'claude_desktop'
                  ? 'In Claude, open Settings -> Connectors -> Add custom connector, paste the link, and sign in with your company account.'
                  : 'Copy any command below into your terminal and sign in once in your browser.'}
              </CardDescription>
            </div>
            {allCommands && client !== 'claude_desktop' && (
              <CopyButton value={allCommands} label="Copy All Commands" variant="default" />
            )}
          </div>
        </CardHeader>

        <CardContent className="space-y-4">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <Tabs
              value={client}
              onValueChange={(v) => {
                if (
                  v === 'claude_code' ||
                  v === 'codex' ||
                  v === 'opencode' ||
                  v === 'claude_desktop'
                ) {
                  setClient(v)
                }
              }}
            >
              <TabsList>
                <TabsTrigger value="claude_desktop">Claude App</TabsTrigger>
                <TabsTrigger value="claude_code">Claude Code</TabsTrigger>
                <TabsTrigger value="codex">Codex</TabsTrigger>
                <TabsTrigger value="opencode">OpenCode</TabsTrigger>
              </TabsList>
            </Tabs>
            <span className="text-xs text-muted-foreground">
              {mcpEntries.length} {mcpEntries.length === 1 ? 'app' : 'apps'} ready
            </span>
          </div>

          {mcpEntries.length === 0 ? (
            <div className="rounded-2xl border border-dashed bg-muted/20 p-10 text-center text-sm text-muted-foreground">
              No apps assigned yet. Browse the Catalog to request access.
            </div>
          ) : (
            <div className="space-y-3">
              {mcpEntries.map((entry) => {
                const cmd = entry.install_commands?.[client] ?? ''
                const copyValue =
                  client === 'claude_desktop' ? (entry.install_commands?.mcp_url ?? cmd) : cmd
                return (
                  <div key={entry.slug} className="space-y-2.5 rounded-2xl border p-4">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex flex-wrap items-center gap-2">
                        <button
                          type="button"
                          onClick={() => onOpenApp(entry.slug)}
                          className="text-sm font-semibold hover:underline"
                        >
                          {entry.name}
                        </button>
                        {entry.role && (
                          <Badge variant="secondary" className="text-[11px] font-normal">
                            {entry.role}
                          </Badge>
                        )}
                      </div>
                      {entry.url && (
                        <Button
                          type="button"
                          size="xs"
                          variant="ghost"
                          onClick={() => window.open(entry.url, '_blank', 'noopener,noreferrer')}
                        >
                          Open web app
                          <ExternalLink className="size-3" />
                        </Button>
                      )}
                    </div>

                    <div className="flex items-start justify-between gap-3 rounded-xl bg-muted/40 px-3 py-2.5">
                      <pre className="flex items-start gap-2 overflow-x-auto font-mono text-xs whitespace-pre-wrap">
                        <Terminal className="mt-0.5 size-3.5 shrink-0 text-muted-foreground" />
                        <span>{cmd}</span>
                      </pre>
                      <CopyButton
                        value={copyValue}
                        label={client === 'claude_desktop' ? 'Copy Link' : 'Copy'}
                        size="xs"
                      />
                    </div>
                  </div>
                )
              })}
            </div>
          )}
        </CardContent>
      </Card>

      {webEntries.length > 0 && (
        <Card>
          <CardHeader>
            <CardTitle className="text-base">Web-only Apps</CardTitle>
            <CardDescription>Browser apps you can open directly.</CardDescription>
          </CardHeader>
          <CardContent className="space-y-2">
            {webEntries.map((entry) => (
              <div
                key={entry.slug}
                className="flex items-center justify-between gap-3 rounded-2xl border px-4 py-3"
              >
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => onOpenApp(entry.slug)}
                    className="text-sm font-medium hover:underline"
                  >
                    {entry.name}
                  </button>
                  {entry.role && (
                    <Badge variant="outline" className="text-[11px] font-normal">
                      {entry.role}
                    </Badge>
                  )}
                </div>
                {entry.url && (
                  <Button
                    type="button"
                    size="xs"
                    variant="outline"
                    onClick={() => window.open(entry.url, '_blank', 'noopener,noreferrer')}
                  >
                    Open
                    <ExternalLink className="size-3" />
                  </Button>
                )}
              </div>
            ))}
          </CardContent>
        </Card>
      )}
    </div>
  )
}
