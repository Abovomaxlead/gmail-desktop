/**
 * Electron preload script: builds the `window.gmailNative` API exposed to the renderer
 * via contextBridge. Provides a generic `invoke` passthrough to main-process IPC handlers
 * plus typed subscriptions for pushed events (store changes, open-thread requests,
 * notification sounds, pane changes, mailto seeds, cross-account transfer completion, and
 * pane-load fallback), each returning an unsubscribe function.
 */

import { contextBridge, ipcRenderer } from 'electron'
import type { ComposeSeed, Pane, StoreChangedEvent } from '../shared/types'

const api = {
  invoke: (channel: string, ...args: unknown[]): Promise<unknown> => ipcRenderer.invoke(channel, ...args),
  onStoreChanged: (cb: (ev: StoreChangedEvent) => void): (() => void) => {
    const listener = (_: unknown, ev: StoreChangedEvent) => cb(ev)
    ipcRenderer.on('store-changed', listener)
    return () => {
      ipcRenderer.removeListener('store-changed', listener)
    }
  },
  onOpenThread: (cb: (p: { accountId: number; threadId: string }) => void): (() => void) => {
    const listener = (_: unknown, p: { accountId: number; threadId: string }) => cb(p)
    ipcRenderer.on('open-thread', listener)
    return () => {
      ipcRenderer.removeListener('open-thread', listener)
    }
  },
  onNotificationSound: (cb: (id: string) => void): (() => void) => {
    const listener = (_: unknown, id: string) => cb(id)
    ipcRenderer.on('notification:sound', listener)
    return () => {
      ipcRenderer.removeListener('notification:sound', listener)
    }
  },
  onPaneChanged: (cb: (pane: Pane) => void): (() => void) => {
    const listener = (_: unknown, pane: Pane) => cb(pane)
    ipcRenderer.on('shell:paneChanged', listener)
    return () => {
      ipcRenderer.removeListener('shell:paneChanged', listener)
    }
  },
  // A mailto: link (single-instance second-instance/open-url, or first launch)
  // arrives here already parsed into a ComposeSeed by the main process.
  onMailtoSeed: (cb: (seed: ComposeSeed) => void): (() => void) => {
    const listener = (_: unknown, seed: ComposeSeed) => cb(seed)
    ipcRenderer.on('shell:mailto', listener)
    return () => {
      ipcRenderer.removeListener('shell:mailto', listener)
    }
  },
  // A cross-account copy finished: the main process reports the copied
  // thread's subject and the target account's email for a completion toast.
  onTransferDone: (cb: (p: { subject: string; targetEmail: string }) => void): (() => void) => {
    const listener = (_: unknown, p: { subject: string; targetEmail: string }) => cb(p)
    ipcRenderer.on('shell:transferDone', listener)
    return () => {
      ipcRenderer.removeListener('shell:transferDone', listener)
    }
  },
  onPaneFallback: (cb: (pane: Pane, url: string, message: string) => void): (() => void) => {
    const listener = (_: unknown, pane: Pane, url: string, message: string) => cb(pane, url, message)
    ipcRenderer.on('shell:paneFallback', listener)
    return () => {
      ipcRenderer.removeListener('shell:paneFallback', listener)
    }
  },
}

contextBridge.exposeInMainWorld('gmailNative', api)

export type GmailNativeApi = typeof api
