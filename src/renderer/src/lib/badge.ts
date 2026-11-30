/**
 * Renderer-only helper that renders the OS taskbar unread-count overlay icon.
 */

import { badgeText } from './unreadBadge'

/**
 * Renders the taskbar overlay icon: a filled red circle with the unread count
 * (capped '99+'). Returns a PNG data URL, or null when there is nothing to show
 * (count <= 0) so the caller can clear the overlay. Canvas-based, renderer-only.
 */
export function renderBadgeIcon(count: number): string | null {
  const text = badgeText(count)
  if (!text) return null
  const size = 32
  const canvas = document.createElement('canvas')
  canvas.width = size
  canvas.height = size
  const g = canvas.getContext('2d')
  if (!g) return null
  g.fillStyle = '#d93025'
  g.beginPath()
  g.arc(size / 2, size / 2, size / 2, 0, Math.PI * 2)
  g.fill()
  g.fillStyle = '#ffffff'
  g.font = `bold ${text.length > 2 ? 15 : 20}px sans-serif`
  g.textAlign = 'center'
  g.textBaseline = 'middle'
  g.fillText(text, size / 2, size / 2 + 1)
  return canvas.toDataURL('image/png')
}
