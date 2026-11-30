/**
 * Renders a compose template as a small, inert thumbnail: the real template
 * HTML laid out at full width and scaled down with a CSS transform, so what
 * the user sees is exactly what applying the template produces and cannot
 * drift from it. The markup is sanitized first — a saved template is whatever
 * was in the user's compose body, and this injects into app chrome rather
 * than a sandboxed iframe.
 */

import { previewHtml } from './templates'

// The template HTML is authored around a ~600px body; render it at that width
// and scale the whole thing into the card so proportions stay truthful.
const SOURCE_WIDTH = 600
const BOX_W = 168
const BOX_H = 200
const SCALE = BOX_W / SOURCE_WIDTH

export function TemplatePreview({ html }: { html: string }) {
  return (
    <div
      className="overflow-hidden rounded border border-[var(--hairline-strong)] bg-white"
      style={{ width: BOX_W, height: BOX_H }}
      aria-hidden="true"
    >
      <div
        style={{
          width: SOURCE_WIDTH,
          height: BOX_H / SCALE,
          transform: `scale(${SCALE})`,
          transformOrigin: 'top left',
          pointerEvents: 'none',
        }}
        dangerouslySetInnerHTML={{ __html: previewHtml(html) }}
      />
    </div>
  )
}
