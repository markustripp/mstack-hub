export async function mcpCall<T = unknown>(
  name: string,
  args: object = {},
): Promise<T> {
  const res = await fetch('/api/mcp', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ name, args }),
  })
  const data = (await res.json()) as { result?: T; error?: string }
  if (res.status === 401) {
    window.location.assign(`${window.location.origin}/auth/login`)
    throw new Error('Sign-in expired')
  }
  if (!res.ok || data.error) {
    throw new Error(data.error ?? `Request failed (${res.status})`)
  }
  return data.result as T
}
