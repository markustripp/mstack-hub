#!/usr/bin/env node
// End-to-end smoke check for mstack-hub.
// Usage: node scripts/smoke.mjs [mcp-url]

const mcpUrl = (process.argv[2] || 'http://127.0.0.1:3080/mcp').replace(/\/$/, '')
const baseUrl = mcpUrl.replace(/\/mcp$/, '')

function assert(cond, msg) {
  if (!cond) {
    console.error('FAIL:', msg)
    process.exit(1)
  }
}

async function main() {
  // 1. /health
  const healthRes = await fetch(`${baseUrl}/health`)
  assert(healthRes.ok, `/health returned ${healthRes.status}`)
  const health = await healthRes.json()
  assert(health.ok === true, `/health body missing ok:true`)
  console.log('OK  /health ->', JSON.stringify(health))

  // 2. Unauthenticated /mcp must return 401 with RFC 9728 WWW-Authenticate
  const mcpRes = await fetch(mcpUrl, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'initialize', params: {} }),
  })
  assert(mcpRes.status === 401, `/mcp returned ${mcpRes.status}, expected 401`)
  const wwwAuth = mcpRes.headers.get('www-authenticate') || ''
  assert(wwwAuth.includes('resource_metadata='), `WWW-Authenticate missing resource_metadata: ${wwwAuth}`)
  console.log('OK  /mcp (unauth) -> 401 with RFC 9728 challenge')

  // 3. Protected resource metadata
  const metaRes = await fetch(`${baseUrl}/.well-known/oauth-protected-resource/mcp`)
  assert(metaRes.ok, `metadata returned ${metaRes.status}`)
  const meta = await metaRes.json()
  assert(meta.resource === mcpUrl, `metadata.resource=${meta.resource}, expected ${mcpUrl}`)
  assert(Array.isArray(meta.authorization_servers) && meta.authorization_servers.length > 0, 'missing authorization_servers')
  console.log('OK  /.well-known/oauth-protected-resource/mcp ->', meta.resource)

  // 4. Internal bridge without secret must reject (401 or 503)
  const intRes = await fetch(`${baseUrl}/internal/resources`)
  assert(intRes.status === 401 || intRes.status === 503, `/internal/resources returned ${intRes.status}, expected 401 or 503`)
  console.log(`OK  /internal/resources (no secret) -> ${intRes.status}`)

  console.log('\nALL SMOKE CHECKS PASSED')
}

main().catch((err) => {
  console.error('ERROR:', err)
  process.exit(1)
})
