export interface PushConfig {
  relayUrl: string
  topicName: string
}

const WS_SCHEME_RE = /^wss?:\/\//i

export function loadPushConfig(env: NodeJS.ProcessEnv = process.env): PushConfig | null {
  const relayUrl = env['GMAIL_PUSH_RELAY_URL']?.trim()
  const topicName = env['GMAIL_PUSH_TOPIC']?.trim()
  if (!relayUrl || !topicName) return null
  if (!WS_SCHEME_RE.test(relayUrl)) return null
  return { relayUrl, topicName }
}
