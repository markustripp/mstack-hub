import { createHash, randomBytes } from 'node:crypto'
import { NextResponse, type NextRequest } from 'next/server'

import { clientId, cookie, issuer, mcpUrl, requestOrigin, scope } from '@/lib/hub'

export const GET = (req: NextRequest) => {
  const verifier = randomBytes(32).toString('base64url')
  const state = randomBytes(16).toString('base64url')
  const rawReturn = req.nextUrl.searchParams.get('returnTo')
  const returnTo = rawReturn && rawReturn.startsWith('/') && !rawReturn.startsWith('//')
    ? rawReturn
    : '/'

  const url = new URL(`${issuer}/oauth2/authorize`)
  url.search = new URLSearchParams({
    response_type: 'code',
    client_id: clientId,
    redirect_uri: `${requestOrigin(req)}/auth/callback`,
    scope,
    state,
    code_challenge: createHash('sha256').update(verifier).digest('base64url'),
    code_challenge_method: 'S256',
    resource: mcpUrl,
  }).toString()

  const res = NextResponse.redirect(url)
  res.cookies.set(
    cookie.oauth,
    JSON.stringify({ verifier, state, returnTo }),
    {
      httpOnly: true,
      sameSite: 'lax',
      secure: process.env.NODE_ENV === 'production',
      path: '/',
      maxAge: 600,
    },
  )
  return res
}
