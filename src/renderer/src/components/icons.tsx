/**
 * Shared inline-SVG icon set used throughout the renderer. Electron under
 * WSLg/Windows often lacks an emoji fallback font, so emoji/pseudo-icon
 * glyphs (trash, star, check, close, …) render as empty tofu boxes — every
 * icon-duty glyph is drawn from this module instead. Icons follow a common
 * language: 24 viewBox, stroke currentColor, round caps/joins, color
 * inherited from the host element's CSS `color`; paths mirror
 * docs/design/Gmail.dc.html where that surface exists.
 */

import type { CSSProperties, SVGProps } from 'react'

export interface IconProps {
  size?: number
  className?: string
  style?: CSSProperties
  strokeWidth?: number
  title?: string
}

// Stroked icon base: fill none, currentColor stroke, round line treatment.
function Icon({ size = 20, strokeWidth = 1.9, title, children, ...rest }: SVGProps<SVGSVGElement> & IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden={title ? undefined : true}
      {...rest}
    >
      {title ? <title>{title}</title> : null}
      {children}
    </svg>
  )
}

// Gmail's importance marker: the double chevron shown beside a subject line.
// Filled so it reads as a marker rather than another clickable outline icon.
export function Important(props: IconProps) {
  return (
    <Icon {...props} fill="currentColor" stroke="none">
      <path d="M4 5h5l5 7-5 7H4l5-7-5-7Z" />
      <path d="M12 5h5l5 7-5 7h-5l5-7-5-7Z" />
    </Icon>
  )
}

export function Star(props: IconProps) {
  return (
    <Icon {...props}>
      <polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2" />
    </Icon>
  )
}

// Filled star: fill inherits currentColor so the caller's `color` (e.g.
// #f9ab00) paints it. Keep the caller's existing star color logic.
export function StarFilled({ size = 20, strokeWidth = 1.9, title, style, ...rest }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="currentColor"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      style={style}
      aria-hidden={title ? undefined : true}
      {...(rest as SVGProps<SVGSVGElement>)}
    >
      {title ? <title>{title}</title> : null}
      <polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2" />
    </svg>
  )
}

export function Check(props: IconProps) {
  return (
    <Icon strokeWidth={2.5} {...props}>
      <polyline points="20 6 9 17 4 12" />
    </Icon>
  )
}

export function Dash(props: IconProps) {
  return (
    <Icon strokeWidth={2.5} {...props}>
      <line x1="6" y1="12" x2="18" y2="12" />
    </Icon>
  )
}

export function Close(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <line x1="18" y1="6" x2="6" y2="18" />
      <line x1="6" y1="6" x2="18" y2="18" />
    </Icon>
  )
}

export function Plus(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <line x1="12" y1="5" x2="12" y2="19" />
      <line x1="5" y1="12" x2="19" y2="12" />
    </Icon>
  )
}

export function Trash(props: IconProps) {
  return (
    <Icon {...props}>
      <polyline points="3 6 5 6 21 6" />
      <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
    </Icon>
  )
}

export function Archive(props: IconProps) {
  return (
    <Icon {...props}>
      <polyline points="21 8 21 21 3 21 3 8" />
      <rect x="1" y="3" width="22" height="5" />
      <line x1="10" y1="12" x2="14" y2="12" />
    </Icon>
  )
}

export function Folder(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
    </Icon>
  )
}

export function Search(props: IconProps) {
  return (
    <Icon {...props}>
      <circle cx="11" cy="11" r="8" />
      <line x1="21" y1="21" x2="16.65" y2="16.65" />
    </Icon>
  )
}

export function Tag(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M20.59 13.41 13.41 20.59a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82Z" />
      <circle cx="7" cy="7" r="1" fill="currentColor" stroke="none" />
    </Icon>
  )
}

// Closed envelope = "mark as read" (matches the design toolbar's mark-read icon).
export function MarkRead(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M4 4h16c1.1 0 2 .9 2 2v12c0 1.1-.9 2-2 2H4c-1.1 0-2-.9-2-2V6c0-1.1.9-2 2-2z" />
      <polyline points="22 6 12 13 2 6" />
    </Icon>
  )
}

// Open envelope = "mark as unread".
export function MarkUnread(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M21.2 8.4c.5.38.8.97.8 1.6v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V10a2 2 0 0 1 .8-1.6l8-6a2 2 0 0 1 2.4 0l8 6Z" />
      <path d="m22 10-8.97 5.7a1.94 1.94 0 0 1-2.06 0L2 10" />
    </Icon>
  )
}

// Alarm clock = snooze (design's snoozed-action icon, with alarm arms).
export function Snooze(props: IconProps) {
  return (
    <Icon {...props}>
      <circle cx="12" cy="13" r="8" />
      <polyline points="12 9 12 13 15 15" />
      <path d="M5 3L2 6M22 6l-3-3" />
    </Icon>
  )
}

// Plain clock = pending/in-progress status (design's snoozed sidebar icon).
export function Clock(props: IconProps) {
  return (
    <Icon strokeWidth={1.8} {...props}>
      <circle cx="12" cy="12" r="9" />
      <polyline points="12 8 12 12 15 14" />
    </Icon>
  )
}

export function Refresh(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <polyline points="23 4 23 10 17 10" />
      <path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10" />
    </Icon>
  )
}

export function ArrowLeft(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <line x1="19" y1="12" x2="5" y2="12" />
      <polyline points="12 19 5 12 12 5" />
    </Icon>
  )
}

export function ChevronDown(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <polyline points="6 9 12 15 18 9" />
    </Icon>
  )
}

export function Warning(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <path d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0z" />
      <line x1="12" y1="9" x2="12" y2="13" />
      <line x1="12" y1="17" x2="12.01" y2="17" />
    </Icon>
  )
}

export function Bell(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M18 8a6 6 0 0 0-12 0c0 7-3 9-3 9h18s-3-2-3-9" />
      <path d="M13.73 21a2 2 0 0 1-3.46 0" />
    </Icon>
  )
}

export function BellOff(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M13.73 21a2 2 0 0 1-3.46 0" />
      <path d="M18.63 13A17.89 17.89 0 0 1 18 8" />
      <path d="M6.26 6.26A5.86 5.86 0 0 0 6 8c0 7-3 9-3 9h14" />
      <path d="M18 8a6 6 0 0 0-9.33-5" />
      <line x1="1" y1="1" x2="23" y2="23" />
    </Icon>
  )
}

export function Attach(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M21.44 11.05l-9.19 9.19a6 6 0 0 1-8.49-8.49l9.19-9.19a4 4 0 0 1 5.66 5.66l-9.2 9.19a2 2 0 0 1-2.83-2.83l8.49-8.48" />
    </Icon>
  )
}

export function Link(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
      <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
    </Icon>
  )
}

// Bold / Italic / Underline / RemoveFormat drive the signature WYSIWYG toolbar.
// Stroked to match the set (24 viewBox, currentColor, round caps).
export function Bold(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <path d="M6 4h8a4 4 0 0 1 0 8H6z" />
      <path d="M6 12h9a4 4 0 0 1 0 8H6z" />
    </Icon>
  )
}

export function Italic(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <line x1="19" y1="4" x2="10" y2="4" />
      <line x1="14" y1="20" x2="5" y2="20" />
      <line x1="15" y1="4" x2="9" y2="20" />
    </Icon>
  )
}

export function Underline(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <path d="M6 4v6a6 6 0 0 0 12 0V4" />
      <line x1="4" y1="21" x2="20" y2="21" />
    </Icon>
  )
}

// A "T" with a small x — clear/remove formatting.
export function RemoveFormat(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <path d="M4 7V4h16v3" />
      <path d="M5 20h6" />
      <path d="M13 4 8 20" />
      <line x1="15" y1="15" x2="20" y2="20" />
      <line x1="20" y1="15" x2="15" y2="20" />
    </Icon>
  )
}

export function ListBullet(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <line x1="8" y1="6" x2="21" y2="6" />
      <line x1="8" y1="12" x2="21" y2="12" />
      <line x1="8" y1="18" x2="21" y2="18" />
      <line x1="3" y1="6" x2="3.01" y2="6" />
      <line x1="3" y1="12" x2="3.01" y2="12" />
      <line x1="3" y1="18" x2="3.01" y2="18" />
    </Icon>
  )
}

export function Send(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <line x1="22" y1="2" x2="11" y2="13" />
      <polygon points="22 2 15 22 11 13 2 9 22 2" />
    </Icon>
  )
}

export function Reply(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <polyline points="9 17 4 12 9 7" />
      <path d="M20 18v-2a4 4 0 0 0-4-4H4" />
    </Icon>
  )
}

export function ReplyAll(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <polyline points="7 17 2 12 7 7" />
      <polyline points="12 17 7 12 12 7" />
      <path d="M22 18v-2a4 4 0 0 0-4-4H2" />
    </Icon>
  )
}

export function Forward(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <polyline points="15 17 20 12 15 7" />
      <path d="M4 18v-2a4 4 0 0 1 4-4h12" />
    </Icon>
  )
}

// Strikethrough — inline text style for the rich-text toolbar.
export function Strikethrough(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <path d="M16 4H9a3 3 0 0 0-2.83 4" />
      <path d="M14 12a4 4 0 0 1 0 8H6" />
      <line x1="4" y1="12" x2="20" y2="12" />
    </Icon>
  )
}

// Ordered (numbered) list.
export function ListNumber(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <line x1="10" y1="6" x2="21" y2="6" />
      <line x1="10" y1="12" x2="21" y2="12" />
      <line x1="10" y1="18" x2="21" y2="18" />
      <path d="M4 6h1v4" />
      <path d="M4 10h2" />
      <path d="M6 18H4c0-1 2-2 2-3s-1-1.5-2-1" />
    </Icon>
  )
}

export function AlignLeft(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <line x1="21" y1="6" x2="3" y2="6" />
      <line x1="15" y1="12" x2="3" y2="12" />
      <line x1="21" y1="18" x2="3" y2="18" />
    </Icon>
  )
}

export function AlignCenter(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <line x1="21" y1="6" x2="3" y2="6" />
      <line x1="18" y1="12" x2="6" y2="12" />
      <line x1="21" y1="18" x2="3" y2="18" />
    </Icon>
  )
}

export function AlignRight(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <line x1="21" y1="6" x2="3" y2="6" />
      <line x1="21" y1="12" x2="9" y2="12" />
      <line x1="21" y1="18" x2="3" y2="18" />
    </Icon>
  )
}

// Increase indent (arrow pointing into the text block).
export function Indent(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <polyline points="3 8 7 12 3 16" />
      <line x1="21" y1="6" x2="11" y2="6" />
      <line x1="21" y1="12" x2="11" y2="12" />
      <line x1="21" y1="18" x2="11" y2="18" />
    </Icon>
  )
}

// Decrease indent (arrow pointing out of the text block).
export function Outdent(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <polyline points="7 8 3 12 7 16" />
      <line x1="21" y1="6" x2="11" y2="6" />
      <line x1="21" y1="12" x2="11" y2="12" />
      <line x1="21" y1="18" x2="11" y2="18" />
    </Icon>
  )
}

// Blockquote — a quote bar beside indented lines.
export function Quote(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <line x1="6" y1="5" x2="6" y2="19" />
      <line x1="10" y1="7" x2="20" y2="7" />
      <line x1="10" y1="12" x2="20" y2="12" />
      <line x1="10" y1="17" x2="20" y2="17" />
    </Icon>
  )
}

export function Image(props: IconProps) {
  return (
    <Icon {...props}>
      <rect x="3" y="3" width="18" height="18" rx="2" ry="2" />
      <circle cx="8.5" cy="8.5" r="1.5" />
      <polyline points="21 15 16 10 5 21" />
    </Icon>
  )
}

// Text color — an "A" over a solid color bar (the bar paints in currentColor).
export function TextColor(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <path d="M4 16 9 5l5 11" />
      <line x1="6" y1="12" x2="12" y2="12" />
      <rect x="4" y="19" width="14" height="2.4" rx="1" fill="currentColor" stroke="none" />
    </Icon>
  )
}

// Highlight — a marker/pen with a color bar under it.
export function Highlight(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <path d="M4 14l6-6 4 4-6 6H4z" />
      <line x1="10" y1="8" x2="14" y2="12" />
      <rect x="4" y="19" width="16" height="2.4" rx="1" fill="currentColor" stroke="none" />
    </Icon>
  )
}

// Text size — a large and a small "A".
export function FontSize(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <path d="M2 18 6 7l4 11" />
      <line x1="3.2" y1="14" x2="8.8" y2="14" />
      <path d="M14 18 16.5 11 19 18" />
      <line x1="14.8" y1="15.5" x2="18.2" y2="15.5" />
    </Icon>
  )
}

// --- Composer window + toolbar icons (match docs/design/Gmail.dc.html) ---

// Maximize / full-screen: two arrows to opposite corners.
export function Expand(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <polyline points="15 3 21 3 21 9" />
      <polyline points="9 21 3 21 3 15" />
      <line x1="21" y1="3" x2="14" y2="10" />
      <line x1="3" y1="21" x2="10" y2="14" />
    </Icon>
  )
}

// Person with a plus — add recipient (Cc/Bcc affordance).
export function PersonAdd(props: IconProps) {
  return (
    <Icon {...props}>
      <path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2" />
      <circle cx="9" cy="7" r="4" />
      <line x1="19" y1="8" x2="19" y2="14" />
      <line x1="22" y1="11" x2="16" y2="11" />
    </Icon>
  )
}

// Smiley — insert emoji.
export function Emoji(props: IconProps) {
  return (
    <Icon {...props}>
      <circle cx="12" cy="12" r="9" />
      <path d="M8 14s1.5 2 4 2 4-2 4-2" />
      <line x1="9" y1="9.5" x2="9.01" y2="9.5" />
      <line x1="15" y1="9.5" x2="15.01" y2="9.5" />
    </Icon>
  )
}

// Google Drive silhouette — insert from Drive.
export function Drive(props: IconProps) {
  return (
    <Icon strokeWidth={1.8} {...props}>
      <path d="M12 4 3 19h18z" />
      <line x1="7.5" y1="19" x2="12" y2="11" />
      <line x1="16.5" y1="19" x2="12" y2="11" />
    </Icon>
  )
}

// Pencil — edit / insert signature.
export function Pen(props: IconProps) {
  return (
    <Icon strokeWidth={1.9} {...props}>
      <path d="M12 20h9" />
      <path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4z" />
    </Icon>
  )
}

// Sectioned rectangle — layout / insert.
export function Layout(props: IconProps) {
  return (
    <Icon strokeWidth={1.9} {...props}>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <line x1="3" y1="9" x2="21" y2="9" />
      <line x1="9" y1="9" x2="9" y2="20" />
    </Icon>
  )
}

// Calendar with a plus — schedule / create event.
export function CalendarAdd(props: IconProps) {
  return (
    <Icon strokeWidth={1.9} {...props}>
      <rect x="3" y="4" width="18" height="17" rx="2" />
      <line x1="3" y1="9" x2="21" y2="9" />
      <line x1="8" y1="2" x2="8" y2="6" />
      <line x1="16" y1="2" x2="16" y2="6" />
      <line x1="12" y1="12" x2="12" y2="17" />
      <line x1="9.5" y1="14.5" x2="14.5" y2="14.5" />
    </Icon>
  )
}

// Printer — print the message.
export function Print(props: IconProps) {
  return (
    <Icon strokeWidth={1.8} {...props}>
      <polyline points="6 9 6 2 18 2 18 9" />
      <path d="M6 18H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h16a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2" />
      <rect x="6" y="14" width="12" height="8" />
    </Icon>
  )
}

// "A" with a check — spell check.
export function SpellCheck(props: IconProps) {
  return (
    <Icon strokeWidth={1.9} {...props}>
      <path d="M4 15 8 6l4 9" />
      <line x1="5.4" y1="12" x2="10.6" y2="12" />
      <polyline points="13.5 14.5 16 17 21 11.5" />
    </Icon>
  )
}

// "T" with a slash — plain-text mode.
export function PlainText(props: IconProps) {
  return (
    <Icon strokeWidth={1.9} {...props}>
      <line x1="5" y1="6" x2="15" y2="6" />
      <line x1="10" y1="6" x2="10" y2="16" />
      <line x1="4" y1="20" x2="20" y2="8" />
    </Icon>
  )
}

// Right-pointing chevron — submenu affordance.
export function ChevronRight(props: IconProps) {
  return (
    <Icon strokeWidth={2} {...props}>
      <polyline points="9 6 15 12 9 18" />
    </Icon>
  )
}

// Three vertical dots — more options.
export function DotsVertical(props: IconProps) {
  return (
    <Icon strokeWidth={2.6} {...props}>
      <line x1="12" y1="5" x2="12.01" y2="5" />
      <line x1="12" y1="12" x2="12.01" y2="12" />
      <line x1="12" y1="19" x2="12.01" y2="19" />
    </Icon>
  )
}

// Filled dot — a label's color swatch. Caller sets `color`/style.
export function Dot({ size = 12, style }: IconProps) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="currentColor" style={style} aria-hidden>
      <circle cx="12" cy="12" r="7" />
    </svg>
  )
}
