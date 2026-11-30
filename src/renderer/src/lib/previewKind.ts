/**
 * Attachment preview-kind classifier. Decides which renderer the attachment
 * preview overlay should use (image/pdf/text/audio/video) for a given
 * attachment, or null for the no-preview file card. MIME type is
 * authoritative when specific; a generic/empty MIME falls back to sniffing
 * the filename extension.
 */

// Decides which renderer the attachment preview overlay uses for a given
// attachment, or null for the no-preview file card. MIME is authoritative
// when specific; the generic application/octet-stream (or an empty MIME)
// that Gmail sometimes reports falls back to the filename extension.
export type PreviewKind = 'image' | 'pdf' | 'text' | 'audio' | 'video'

const TEXT_MIMES = new Set(['application/json', 'application/xml'])

const EXT_KINDS: Record<string, PreviewKind> = {
  png: 'image',
  jpg: 'image',
  jpeg: 'image',
  gif: 'image',
  webp: 'image',
  bmp: 'image',
  pdf: 'pdf',
  txt: 'text',
  csv: 'text',
  log: 'text',
  md: 'text',
  xml: 'text',
  json: 'text',
  mp3: 'audio',
  wav: 'audio',
  ogg: 'audio',
  m4a: 'audio',
  mp4: 'video',
  webm: 'video',
}

export function previewKind(mimeType: string, filename: string): PreviewKind | null {
  const mime = mimeType.trim().toLowerCase().split(';')[0].trim()
  if (mime.startsWith('image/')) return 'image'
  if (mime.startsWith('audio/')) return 'audio'
  if (mime.startsWith('video/')) return 'video'
  if (mime.startsWith('text/')) return 'text'
  if (mime === 'application/pdf') return 'pdf'
  if (TEXT_MIMES.has(mime)) return 'text'
  if (mime === '' || mime === 'application/octet-stream') {
    const dot = filename.lastIndexOf('.')
    if (dot === -1 || dot === filename.length - 1) return null
    return EXT_KINDS[filename.slice(dot + 1).toLowerCase()] ?? null
  }
  return null
}
