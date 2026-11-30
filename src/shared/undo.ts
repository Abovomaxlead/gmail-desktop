/**
 * Undo for ordinary thread actions. Archive, spam, mute, move and label changes
 * are all label mutations, so undoing one is another label mutation: given what
 * the thread's labels were before the action and the delta the action applied,
 * inverseDelta produces the delta that puts it back. Pure — the caller feeds the
 * result to the same thread:setLabels endpoint the actions themselves use.
 */

// A label mutation, in the add/remove shape Gmail's threads.modify takes.
export interface LabelDelta {
  add: string[]
  remove: string[]
}

/**
 * The delta that returns a thread to `before`, having just applied `applied`.
 *
 * Only labels the thread genuinely carried are re-added and only labels it
 * genuinely lacked are removed, so an undo can never invent state: archiving a
 * thread that was not in the inbox and then undoing it does not file it into the
 * inbox, and undoing "add SPAM" on a thread that was already spam does nothing.
 */
export function inverseDelta(before: string[], applied: LabelDelta): LabelDelta {
  const had = new Set(before)
  return {
    // The action removed these; put back the ones that were really there.
    add: applied.remove.filter((id) => had.has(id)),
    // The action added these; take away the ones that were not there before.
    remove: applied.add.filter((id) => !had.has(id)),
  }
}

// True when a delta would change nothing, so the UI can skip offering an undo
// that does nothing when pressed.
export function isEmptyDelta(d: LabelDelta): boolean {
  return d.add.length === 0 && d.remove.length === 0
}
