/**
 * SQLite persistence for user-saved compose layouts (the `compose_templates`
 * table): list newest-first, create from the current message body, rename and
 * delete. Templates are global, not per-account — a layout is the user's own
 * boilerplate, not account state.
 */

import type { DB } from './db'
import type { ComposeTemplate } from '../../shared/types'

interface RawTemplate {
  id: number
  name: string
  html: string
  created_at: number
}

function toTemplate(r: RawTemplate): ComposeTemplate {
  return { id: r.id, name: r.name, html: r.html, createdAt: r.created_at }
}

export function listTemplates(db: DB): ComposeTemplate[] {
  const rows = db
    .prepare(`SELECT id, name, html, created_at FROM compose_templates ORDER BY id DESC`)
    .all() as RawTemplate[]
  return rows.map(toTemplate)
}

export function createTemplate(db: DB, name: string, html: string): ComposeTemplate {
  const info = db.prepare(`INSERT INTO compose_templates (name, html) VALUES (?, ?)`).run(name, html)
  const row = db
    .prepare(`SELECT id, name, html, created_at FROM compose_templates WHERE id = ?`)
    .get(info.lastInsertRowid) as RawTemplate
  return toTemplate(row)
}

export function renameTemplate(db: DB, id: number, name: string): void {
  db.prepare(`UPDATE compose_templates SET name = ? WHERE id = ?`).run(name, id)
}

export function deleteTemplate(db: DB, id: number): void {
  db.prepare(`DELETE FROM compose_templates WHERE id = ?`).run(id)
}
