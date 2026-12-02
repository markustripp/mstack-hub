import type { MetadataRoute } from 'next'

export default function manifest(): MetadataRoute.Manifest {
  return {
    name: 'mstack Hub',
    short_name: 'mstack Hub',
    description: 'Internal App Store for AI & MCP Services',
    start_url: '/',
    display: 'standalone',
    background_color: '#fafafa',
    theme_color: '#09090b',
  }
}
