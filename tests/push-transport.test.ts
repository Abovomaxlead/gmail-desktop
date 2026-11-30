import { expect, test, vi } from 'vitest'

test('wsTransport.connect returns a PushSocket-shaped object', async () => {
  vi.doMock('ws', () => {
    class FakeWs {
      on() {}
      send() {}
      close() {}
    }
    return { default: FakeWs, WebSocket: FakeWs }
  })
  const { wsTransport } = await import('../src/main/push/transport')
  const sock = wsTransport.connect('wss://example')
  for (const m of ['send', 'close', 'onOpen', 'onMessage', 'onClose', 'onError'] as const) {
    expect(typeof sock[m]).toBe('function')
  }
})
