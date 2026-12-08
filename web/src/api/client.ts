// Same-origin OAuth 2.1 + MCP client for mstack-hub.
// Access tokens stay in JS memory; refresh tokens remain strictly HttpOnly on /auth/*.

export class ToolError extends Error {
  status: number;
  constructor(message: string, status = 400) {
    super(message);
    this.status = status;
  }
}

let cachedToken: { value: string; expiresAt: number } | null = null;
let rpcId = 0;

export async function getAuthConfig(): Promise<{ service: string; mcp_url: string }> {
  const res = await fetch("/auth/config", { cache: "no-store" });
  if (!res.ok) return { service: "mstack Hub", mcp_url: `${window.location.origin}/mcp` };
  return (await res.json()) as { service: string; mcp_url: string };
}

export async function getAccessToken(forceRefresh = false): Promise<string | null> {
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
  await fetch("/auth/logout", { method: "POST", credentials: "same-origin" });
}

export async function mcpCall<T = unknown>(name: string, args: object = {}): Promise<T> {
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
