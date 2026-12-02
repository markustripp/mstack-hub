import { NextResponse, type NextRequest } from 'next/server'

import { clearTokens, requestOrigin } from '@/lib/hub'

export const POST = (req: NextRequest) => {
  const res = NextResponse.redirect(new URL('/', requestOrigin(req)), 303)
  clearTokens(res)
  return res
}
