import WebSocket from 'ws'

export interface PushSocket {
  send(data: string): void
  close(): void
  onOpen(cb: () => void): void
  onMessage(cb: (data: string) => void): void
  onClose(cb: () => void): void
  onError(cb: (e: unknown) => void): void
}

export interface PushTransport {
  connect(url: string): PushSocket
}

export const wsTransport: PushTransport = {
  connect(url) {
    const ws = new WebSocket(url)
    return {
      send: (data) => ws.send(data),
      close: () => ws.close(),
      onOpen: (cb) => ws.on('open', cb),
      onMessage: (cb) => ws.on('message', (d: WebSocket.RawData) => cb(d.toString())),
      onClose: (cb) => ws.on('close', cb),
      onError: (cb) => ws.on('error', cb),
    }
  },
}
