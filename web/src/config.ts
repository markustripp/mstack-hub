import type { HubConfig } from '@/types/hub'

/**
 * Default Hub branding & copy configuration.
 *
 * You can either edit this file directly when building your own image,
 * or override any field at runtime without rebuilding by mounting a JSON file
 * via `MSTACK_HUB_CONFIG_FILE` (served at `/hub-config.json`, merged over these defaults).
 */
export const DEFAULT_HUB_CONFIG: HubConfig = {
  org_name: 'AI Hub',
  logo_svg: null,
  logo_url: null,
  hero_eyebrow: 'AI App Store',
  hero_title: 'Find company AI tools, or build your own app',
  hero_subtitle:
    'Open approved apps in your browser, add them to Claude, or build a new tool for your team in minutes.',
  stale_days: 90,
  theme: 'system',
}

/**
 * Resolves `logo_svg` (raw inline SVG string) or `logo_url` into a safe `<img src>` URL.
 */
export function resolveLogoSrc(config: Pick<HubConfig, 'logo_svg' | 'logo_url'>): string | null {
  const svg = config.logo_svg?.trim()
  if (svg && svg.startsWith('<svg')) {
    return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`
  }
  const url = config.logo_url?.trim()
  return url ? url : null
}
