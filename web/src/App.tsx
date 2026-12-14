import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { ShieldCheck } from 'lucide-react'

import {
  DEFAULT_HUB_CONFIG,
  getAccessToken,
  getHubConfig,
  isMockMode,
  logout,
  mcpCall,
  ToolError,
} from '@/api/client'
import {
  getMockPersona,
  MOCK_PERSONAS,
  type MockPersonaId,
  setMockPersona,
} from '@/api/mock'
import { HubApp, InviteOnboarding } from '@/components/hub-app'
import { DevPersonaBar } from '@/components/shared'
import { Button } from '@/components/ui/button'
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import type { AccessRequest, AppSummary, MySetupResult } from '@/types/hub'

type HubBootstrap =
  | { state: 'signed_out' }
  | { state: 'needs_invite' }
  | { state: 'ready'; setup: MySetupResult; apps: AppSummary[]; requests: AccessRequest[] }

async function loadBootstrap(): Promise<HubBootstrap> {
  const token = await getAccessToken()
  if (!token) return { state: 'signed_out' }
  try {
    const [setup, listed, reqRes] = await Promise.all([
      mcpCall<MySetupResult>('my_setup'),
      mcpCall<{ apps: AppSummary[] }>('apps_list'),
      mcpCall<{ requests: AccessRequest[] }>('access_requests_list').catch(() => ({
        requests: [] as AccessRequest[],
      })),
    ])
    return { state: 'ready', setup, apps: listed.apps, requests: reqRes.requests }
  } catch (err) {
    if (err instanceof ToolError) {
      return { state: err.status === 401 ? 'signed_out' : 'needs_invite' }
    }
    throw err
  }
}

export function App() {
  const queryClient = useQueryClient()
  const [personaId, setPersonaId] = useState<MockPersonaId>(() =>
    isMockMode ? getMockPersona().id : 'admin',
  )
  const inviteParam = new URLSearchParams(window.location.search).get('invite') ?? ''

  const config = useQuery({
    queryKey: ['hub-config'],
    queryFn: getHubConfig,
  })

  const bootstrap = useQuery({
    queryKey: ['hub-bootstrap', personaId],
    queryFn: loadBootstrap,
    retry: false,
  })

  const signOutMutation = useMutation({
    mutationFn: logout,
    onSuccess: () => {
      queryClient.setQueryData<HubBootstrap>(['hub-bootstrap', personaId], {
        state: 'signed_out',
      })
    },
  })

  const handlePersonaChange = (next: MockPersonaId) => {
    setMockPersona(next)
    setPersonaId(next)
  }

  const hubConfig = config.data ?? DEFAULT_HUB_CONFIG
  const orgName = hubConfig.org_name

  if (bootstrap.isLoading) {
    return (
      <div className="flex min-h-screen items-center justify-center text-sm text-muted-foreground">
        Loading {orgName}…
      </div>
    )
  }

  if (bootstrap.isError) {
    return (
      <div className="mx-auto flex min-h-screen max-w-md flex-col justify-center px-6 text-center">
        <Card>
          <CardHeader>
            <CardTitle className="text-base">Connection error</CardTitle>
            <CardDescription>Could not connect to {orgName}. Please try again.</CardDescription>
          </CardHeader>
          <CardContent>
            <Button type="button" onClick={() => void bootstrap.refetch()}>
              Retry
            </Button>
          </CardContent>
        </Card>
      </div>
    )
  }

  const data = bootstrap.data
  if (!data || data.state === 'signed_out') {
    const returnTo = inviteParam ? `/?invite=${encodeURIComponent(inviteParam)}` : '/'
    return (
      <div className="mx-auto flex min-h-screen max-w-md flex-col justify-center px-6">
        <Card>
          <CardHeader>
            <div className="mb-2 flex items-center gap-3">
              <div className="flex size-10 items-center justify-center rounded-xl bg-primary font-mono text-base font-bold text-primary-foreground">
                m
              </div>
              <div>
                <CardTitle className="text-lg">{orgName}</CardTitle>
                <CardDescription className="text-xs">
                  Internal App Store for AI &amp; MCP Services
                </CardDescription>
              </div>
            </div>
          </CardHeader>
          <CardContent className="space-y-5">
            <p className="text-sm leading-relaxed text-muted-foreground">
              Sign in with your company account to browse approved MCP services, internal apps, and
              SaaS connectors, copy client setups, or request access.
            </p>
            <Button
              type="button"
              className="w-full"
              onClick={() =>
                window.location.assign(`/auth/login?returnTo=${encodeURIComponent(returnTo)}`)
              }
            >
              <ShieldCheck className="size-4" />
              Sign in with Company Auth
            </Button>
            <p className="text-center text-[11px] text-muted-foreground">
              OAuth 2.1 + PKCE · Zero-PII (<code className="font-mono">sub</code>-only)
            </p>
          </CardContent>
        </Card>
      </div>
    )
  }

  if (data.state === 'needs_invite') {
    return (
      <InviteOnboarding
        initialToken={inviteParam}
        orgName={orgName}
        onRedeemed={() => {
          window.history.replaceState({}, '', '/')
          void queryClient.invalidateQueries({ queryKey: ['hub-bootstrap'] })
        }}
        onSignOut={() => signOutMutation.mutate()}
      />
    )
  }

  return (
    <>
      <HubApp
        key={personaId}
        config={hubConfig}
        initialSetup={data.setup}
        initialApps={data.apps}
        initialRequests={data.requests}
        onSignOut={() => signOutMutation.mutate()}
      />
      {isMockMode && (
        <DevPersonaBar
          personas={MOCK_PERSONAS}
          activeId={personaId}
          onSelect={handlePersonaChange}
        />
      )}
    </>
  )
}
