import { expect, test } from 'vitest'
import { loadPushConfig } from '../src/main/push/config'

test('returns null when either env var is missing', () => {
  expect(loadPushConfig({})).toBeNull()
  expect(loadPushConfig({ GMAIL_PUSH_RELAY_URL: 'wss://r' })).toBeNull()
  expect(loadPushConfig({ GMAIL_PUSH_TOPIC: 'projects/p/topics/t' })).toBeNull()
})

test('returns config when both env vars are set', () => {
  expect(
    loadPushConfig({ GMAIL_PUSH_RELAY_URL: 'wss://r', GMAIL_PUSH_TOPIC: 'projects/p/topics/t' }),
  ).toEqual({ relayUrl: 'wss://r', topicName: 'projects/p/topics/t' })
})

test('treats blank/whitespace values as missing', () => {
  expect(loadPushConfig({ GMAIL_PUSH_RELAY_URL: '  ', GMAIL_PUSH_TOPIC: 't' })).toBeNull()
})

test('rejects a relayUrl without a ws/wss scheme even when the topic is set', () => {
  expect(
    loadPushConfig({ GMAIL_PUSH_RELAY_URL: 'projects/p/topics/t', GMAIL_PUSH_TOPIC: 't' }),
  ).toBeNull()
  expect(loadPushConfig({ GMAIL_PUSH_RELAY_URL: 'http://relay', GMAIL_PUSH_TOPIC: 't' })).toBeNull()
  expect(
    loadPushConfig({ GMAIL_PUSH_RELAY_URL: 'relay.example.com', GMAIL_PUSH_TOPIC: 't' }),
  ).toBeNull()
})

test('accepts both ws:// and wss:// relay url schemes', () => {
  expect(
    loadPushConfig({ GMAIL_PUSH_RELAY_URL: 'ws://relay.example.com', GMAIL_PUSH_TOPIC: 't' }),
  ).toEqual({ relayUrl: 'ws://relay.example.com', topicName: 't' })
  expect(
    loadPushConfig({ GMAIL_PUSH_RELAY_URL: 'wss://relay.example.com', GMAIL_PUSH_TOPIC: 't' }),
  ).toEqual({ relayUrl: 'wss://relay.example.com', topicName: 't' })
})
