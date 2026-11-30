// Tests: Preview kind detection — MIME type and extension mapping.

import { expect, test } from 'vitest'
import { previewKind, type PreviewKind } from '../src/renderer/src/lib/previewKind'

const cases: [string, string, string, PreviewKind | null][] = [
  // [name, mimeType, filename, expected]
  ['png by mime', 'image/png', 'photo.png', 'image'],
  ['jpeg by mime', 'image/jpeg', 'scan.jpeg', 'image'],
  ['svg counts as image (safe in <img>: scripts never run)', 'image/svg+xml', 'logo.svg', 'image'],
  ['pdf by mime', 'application/pdf', 'report.pdf', 'pdf'],
  ['plain text', 'text/plain', 'notes.txt', 'text'],
  ['html previews as source text, never rendered', 'text/html', 'page.html', 'text'],
  ['csv is text', 'text/csv', 'rows.csv', 'text'],
  ['json is text', 'application/json', 'data.json', 'text'],
  ['xml is text', 'application/xml', 'feed.xml', 'text'],
  ['audio by mime', 'audio/mpeg', 'song.mp3', 'audio'],
  ['audio ogg', 'audio/ogg', 'clip.ogg', 'audio'],
  ['video by mime', 'video/mp4', 'clip.mp4', 'video'],
  ['video webm', 'video/webm', 'demo.webm', 'video'],
  ['mime parameters are stripped', 'text/csv; charset=utf-8', 'rows.csv', 'text'],
  ['mime matching is case-insensitive', 'IMAGE/PNG', 'photo.png', 'image'],
  // --- octet-stream extension fallback ---
  ['octet-stream + .pdf', 'application/octet-stream', 'report.pdf', 'pdf'],
  ['octet-stream + uppercase image ext', 'application/octet-stream', 'scan.JPG', 'image'],
  ['octet-stream + .png', 'application/octet-stream', 'shot.png', 'image'],
  ['octet-stream + .csv', 'application/octet-stream', 'rows.csv', 'text'],
  ['octet-stream + .log', 'application/octet-stream', 'app.log', 'text'],
  ['octet-stream + .md', 'application/octet-stream', 'readme.md', 'text'],
  ['octet-stream + .xml', 'application/octet-stream', 'feed.xml', 'text'],
  ['octet-stream + .txt', 'application/octet-stream', 'notes.txt', 'text'],
  ['octet-stream + .json', 'application/octet-stream', 'data.json', 'text'],
  ['octet-stream + .m4a', 'application/octet-stream', 'voicemail.m4a', 'audio'],
  ['octet-stream + .mp4', 'application/octet-stream', 'video.mp4', 'video'],
  ['octet-stream + .svg does not preview (no MIME sniffing for svg)', 'application/octet-stream', 'logo.svg', null],
  ['octet-stream + unknown ext', 'application/octet-stream', 'archive.zip', null],
  ['octet-stream + no extension', 'application/octet-stream', 'README', null],
  ['octet-stream + trailing dot', 'application/octet-stream', 'weird.', null],
  ['empty mime falls back to extension', '', 'notes.md', 'text'],
  // --- non-previewable ---
  ['docx has no preview', 'application/vnd.openxmlformats-officedocument.wordprocessingml.document', 'letter.docx', null],
  ['xlsx has no preview', 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet', 'sheet.xlsx', null],
  ['zip has no preview', 'application/zip', 'bundle.zip', null],
  ['specific unknown mime wins over previewable extension', 'application/vnd.something', 'file.pdf', null],
]

test.each(cases)('%s', (_name, mimeType, filename, expected) => {
  expect(previewKind(mimeType, filename)).toBe(expected)
})
