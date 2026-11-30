/**
 * Drag-and-drop payload helpers for dragging a label chip. Defines the custom
 * MIME type used on the DataTransfer, and (de)serializes the
 * {accountId, labelId, labelName} payload, validating shape on parse.
 */

export const LABEL_TRANSFER_TYPE = 'application/x-gmail-label'

export interface LabelDragPayload {
  accountId: number
  labelId: string
  labelName: string
}

export function labelDragData(accountId: number, labelId: string, labelName: string): string {
  return JSON.stringify({ accountId, labelId, labelName } satisfies LabelDragPayload)
}

export function parseLabelDrag(data: string): LabelDragPayload | null {
  if (!data) return null
  try {
    const p = JSON.parse(data) as Partial<LabelDragPayload>
    if (typeof p.accountId !== 'number' || typeof p.labelId !== 'string' || typeof p.labelName !== 'string') {
      return null
    }
    return { accountId: p.accountId, labelId: p.labelId, labelName: p.labelName }
  } catch {
    return null
  }
}
