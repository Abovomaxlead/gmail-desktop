/**
 * The built-in notification-sound identities and a runtime type guard.
 * Sounds are synthesized in the renderer (Web Audio) — see
 * src/renderer/src/lib/sound.ts. 'none' means the account fires a silent
 * notification with no tone.
 */
export type NotifySoundId = 'chime' | 'ding' | 'pop' | 'none'

export const NOTIFY_SOUND_IDS: NotifySoundId[] = ['chime', 'ding', 'pop', 'none']

export const DEFAULT_NOTIFY_SOUND: NotifySoundId = 'chime'

export function isNotifySoundId(v: unknown): v is NotifySoundId {
  return typeof v === 'string' && (NOTIFY_SOUND_IDS as string[]).includes(v)
}
