import { NextResponse, type NextRequest } from 'next/server'

import { cookie, requestOrigin, requestTokens, setTokens } from '@/lib/hub'

export const GET = async (req: NextRequest) => {
  const { searchParams } = req.nextUrl
  const origin = requestOrigin(req)
  const saved = req.cookies.get(cookie.oauth)?.value
  let parsed = { verifier: '', state: '', returnTo: '/' }
  if (saved) {
    try {
      parsed = JSON.parse(saved)
    } catch {
      // ignore malformed cookie
    }
  }

  const code = searchParams.get('code')
  if (!code || !parsed.verifier || searchParams.get('state') !== parsed.state) {
    return new NextResponse('Sign-in failed. Please try again.', { status: 400 })
  }

  const tokens = await requestTokens({
    grant_type: 'authorization_code',
    code,
    redirect_uri: `${origin}/auth/callback`,
    code_verifier: parsed.verifier,
  })
  if (!tokens) {
    return new NextResponse('Sign-in failed. Please try again.', { status: 400 })
  }

  const res = NextResponse.redirect(new URL(parsed.returnTo || '/', origin))
  res.cookies.delete({ name: cookie.oauth, path: '/' })
  setTokens(res, tokens)
  return res
}
