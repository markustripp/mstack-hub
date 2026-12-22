// Same-origin OAuth 2.1 + MCP client for mstack-hub.
// Access tokens stay in JS memory; refresh tokens remain strictly HttpOnly on /auth/*.

export const isMockMode =
  import.meta.env.DEV &&
  (import.meta.env.VITE_MOCK === "1" ||
    new URLSearchParams(window.location.search).get("mock") === "1");

export class ToolError extends Error {
  status: number;
  constructor(message: string, status = 400) {
    super(message);
    this.status = status;
  }
}

let cachedToken: { value: string; expiresAt: number } | null = null;
let rpcId = 0;

import { DEFAULT_HUB_CONFIG } from "@/config";
import type { AccessRequest, AppSummary, HubConfig, MySetupResult } from "@/types/hub";

export { DEFAULT_HUB_CONFIG };

export async function getAuthConfig(): Promise<{ service: string; mcp_url: string }> {
  if (isMockMode) {
    return { service: "AI Hub", mcp_url: "https://hub.example.com/mcp" };
  }
  const res = await fetch("/auth/config", { cache: "no-store" });
  if (!res.ok) return { service: "AI Hub", mcp_url: `${window.location.origin}/mcp` };
  return (await res.json()) as { service: string; mcp_url: string };
}

function applyHubConfigToDocument(cfg: HubConfig): HubConfig {
  if (cfg.org_name) {
    document.title = cfg.org_name;
  }
  if (cfg.theme === "light") {
    document.documentElement.classList.remove("dark");
    document.documentElement.style.colorScheme = "light";
  } else if (cfg.theme === "dark") {
    document.documentElement.classList.add("dark");
    document.documentElement.style.colorScheme = "dark";
  } else {
    const prefersDark = window.matchMedia("(prefers-color-scheme: dark)").matches;
    document.documentElement.classList.toggle("dark", prefersDark);
    document.documentElement.style.colorScheme = "";
  }
  return cfg;
}

export async function getHubConfig(): Promise<HubConfig> {
  try {
    const res = await fetch("/hub-config.json", { cache: "no-store" });
    if (res.ok) {
      const text = await res.text();
      if (text.trim().startsWith("{")) {
        const data = JSON.parse(text) as Partial<HubConfig>;
        if (Object.keys(data).length > 0) {
          return applyHubConfigToDocument({ ...DEFAULT_HUB_CONFIG, ...data });
        }
      }
    }
  } catch {
    // fall back to auth config + defaults
  }
  if (isMockMode) {
    return applyHubConfigToDocument({
      ...DEFAULT_HUB_CONFIG,
      org_name: "AI Hub",
      hero_eyebrow: "AI App Store",
    });
  }
  const auth = await getAuthConfig();
  return applyHubConfigToDocument({
    ...DEFAULT_HUB_CONFIG,
    org_name: auth.service || DEFAULT_HUB_CONFIG.org_name,
  });
}

export async function getAccessToken(forceRefresh = false): Promise<string | null> {
  if (isMockMode) return "mock-access-token";
  if (!forceRefresh && cachedToken && cachedToken.expiresAt - Date.now() > 30_000) {
    return cachedToken.value;
  }
  const res = await fetch("/auth/token", {
    credentials: "same-origin",
    cache: "no-store",
  });
  if (res.status === 401) {
    cachedToken = null;
    return null;
  }
  if (!res.ok) {
    throw new ToolError("Could not verify sign-in.", res.status);
  }
  const data = (await res.json()) as { access_token: string; expires_in?: number };
  cachedToken = {
    value: data.access_token,
    expiresAt: Date.now() + (data.expires_in ?? 300) * 1000,
  };
  return cachedToken.value;
}

export async function logout(): Promise<void> {
  cachedToken = null;
  if (isMockMode) return;
  const res = await fetch("/auth/logout", { method: "POST", credentials: "same-origin" });
  try {
    const data = (await res.json()) as { logout_url?: string };
    if (data?.logout_url) {
      window.location.assign(data.logout_url);
    }
  } catch {
    // local cookies already cleared
  }
}

export async function mcpCall<T = unknown>(name: string, args: object = {}): Promise<T> {
  if (isMockMode) {
    const { mockMcpCall } = await import("./mock");
    return mockMcpCall<T>(name, args as Record<string, unknown>);
  }
  const token = await getAccessToken();
  if (!token) {
    throw new ToolError("Not signed in.", 401);
  }

  const run = (bearer: string) =>
    fetch("/mcp", {
      method: "POST",
      headers: {
        authorization: `Bearer ${bearer}`,
        "content-type": "application/json",
        accept: "application/json, text/event-stream",
        "mcp-protocol-version": "2025-11-25",
      },
      body: JSON.stringify({
        jsonrpc: "2.0",
        id: ++rpcId,
        method: "tools/call",
        params: { name, arguments: args },
      }),
    });

  let res = await run(token);
  if (res.status === 401) {
    const refreshed = await getAccessToken(true);
    if (!refreshed) throw new ToolError("Sign-in expired.", 401);
    res = await run(refreshed);
  }
  if (res.status === 401) {
    cachedToken = null;
    throw new ToolError("Sign-in expired.", 401);
  }

  const body = (await res.json()) as {
    error?: { message?: string };
    result?: {
      isError?: boolean;
      content?: Array<{ text?: string }>;
      structuredContent?: T;
    };
  };
  if (body.error) {
    throw new ToolError(body.error.message ?? "Tool call failed.", 400);
  }
  if (body.result?.isError) {
    const text =
      Array.isArray(body.result.content) && body.result.content[0]?.text
        ? String(body.result.content[0].text)
        : JSON.stringify(body.result.content);
    throw new ToolError(text, 400);
  }
  return body.result?.structuredContent as T;
}

export async function loadCatalog() {
  const [catalog, requests] = await Promise.all([
    mcpCall<{ apps: AppSummary[]; setup: MySetupResult }>("apps_list", { include_setup: true }),
    mcpCall<{ requests: AccessRequest[] }>("access_requests_list").catch(() => ({ requests: [] })),
  ]);
  return { ...catalog, requests: requests.requests };
}
