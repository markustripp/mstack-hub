import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ShieldCheck } from "lucide-react";

import {
  getAccessToken,
  getAuthConfig,
  logout,
  mcpCall,
  ToolError,
} from "@/api/client";
import { HubApp, InviteOnboarding } from "@/components/hub-app";
import type { AppSummary, MySetupResult } from "@/types/hub";

type HubBootstrap =
  | { state: "signed_out" }
  | { state: "needs_invite" }
  | { state: "ready"; setup: MySetupResult; apps: AppSummary[] };

async function loadBootstrap(): Promise<HubBootstrap> {
  const token = await getAccessToken();
  if (!token) return { state: "signed_out" };
  try {
    const [setup, listed] = await Promise.all([
      mcpCall<MySetupResult>("my_setup"),
      mcpCall<{ apps: AppSummary[] }>("apps_list"),
    ]);
    return { state: "ready", setup, apps: listed.apps };
  } catch (err) {
    if (err instanceof ToolError) {
      return { state: err.status === 401 ? "signed_out" : "needs_invite" };
    }
    throw err;
  }
}

export function App() {
  const queryClient = useQueryClient();
  const inviteParam = new URLSearchParams(window.location.search).get("invite") ?? "";

  const config = useQuery({
    queryKey: ["auth-config"],
    queryFn: getAuthConfig,
  });

  const bootstrap = useQuery({
    queryKey: ["hub-bootstrap"],
    queryFn: loadBootstrap,
    retry: false,
  });

  const signOutMutation = useMutation({
    mutationFn: logout,
    onSuccess: () => {
      queryClient.setQueryData<HubBootstrap>(["hub-bootstrap"], { state: "signed_out" });
    },
  });

  const orgName = config.data?.service ?? "mstack Hub";

  if (bootstrap.isLoading) {
    return (
      <div className="flex min-h-screen items-center justify-center text-sm text-zinc-500">
        Loading {orgName}…
      </div>
    );
  }

  if (bootstrap.isError) {
    return (
      <div className="mx-auto flex min-h-screen max-w-md flex-col justify-center px-6 text-center">
        <div className="rounded-2xl border border-zinc-200 bg-white p-8 dark:border-zinc-800 dark:bg-zinc-900">
          <p className="mb-4 text-sm text-zinc-600 dark:text-zinc-400">
            Could not connect to {orgName}. Please try again.
          </p>
          <button
            type="button"
            onClick={() => void bootstrap.refetch()}
            className="inline-flex rounded-xl bg-zinc-950 px-4 py-2 text-sm font-medium text-white dark:bg-white dark:text-zinc-950"
          >
            Retry
          </button>
        </div>
      </div>
    );
  }

  const data = bootstrap.data;
  if (!data || data.state === "signed_out") {
    const returnTo = inviteParam ? `/?invite=${encodeURIComponent(inviteParam)}` : "/";
    return (
      <div className="mx-auto flex min-h-screen max-w-md flex-col justify-center px-6">
        <div className="rounded-2xl border border-zinc-200 bg-white p-8 shadow-sm dark:border-zinc-800 dark:bg-zinc-900">
          <div className="mb-6 flex items-center gap-3">
            <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-zinc-950 font-mono text-base font-bold text-white dark:bg-white dark:text-zinc-950">
              m
            </div>
            <div>
              <h1 className="text-lg font-semibold tracking-tight">{orgName}</h1>
              <p className="text-xs text-zinc-500">Internal App Store for AI &amp; MCP Services</p>
            </div>
          </div>

          <p className="mb-6 text-sm leading-relaxed text-zinc-600 dark:text-zinc-400">
            Sign in with your company account to browse approved MCP services, web apps, and SaaS
            connectors, copy client setups, or request access.
          </p>

          <a
            href={`/auth/login?returnTo=${encodeURIComponent(returnTo)}`}
            className="flex w-full items-center justify-center gap-2 rounded-xl bg-zinc-950 px-4 py-2.5 text-sm font-medium text-white transition hover:bg-zinc-800 dark:bg-white dark:text-zinc-950 dark:hover:bg-zinc-200"
          >
            <ShieldCheck className="h-4 w-4" />
            Sign in with Company Auth
          </a>

          <p className="mt-5 text-center text-[11px] text-zinc-400">
            OAuth 2.1 + PKCE · Zero-PII (<code className="font-mono">sub</code>-only)
          </p>
        </div>
      </div>
    );
  }

  if (data.state === "needs_invite") {
    return (
      <InviteOnboarding
        initialToken={inviteParam}
        orgName={orgName}
        onRedeemed={() => {
          window.history.replaceState({}, "", "/");
          void queryClient.invalidateQueries({ queryKey: ["hub-bootstrap"] });
        }}
        onSignOut={() => signOutMutation.mutate()}
      />
    );
  }

  return (
    <HubApp
      orgName={orgName}
      initialSetup={data.setup}
      initialApps={data.apps}
      onSignOut={() => signOutMutation.mutate()}
    />
  );
}
