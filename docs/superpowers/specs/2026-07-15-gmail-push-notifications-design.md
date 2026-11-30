# Design: Realtime notifications via Gmail push + relay

Date: 2026-07-15
Status: Approved (design), pending spec review
Branch: worktree-gmail-push-notifications (from feature/notification-badges)

## Problem

Desktop notifications for new mail arrive with a noticeable delay. Investigation
confirmed the cause is **not** the Gmail API but the app's own sync design:

- Mail is discovered only by a **fixed 45s polling loop** (`src/main/sync/loop.ts:73`,
  called without override at `src/main/index.ts:144`). There is no Gmail push
  (`users.watch` / Cloud Pub-Sub) anywhere in the codebase.
- The OS `Notification` fires only **after the entire per-account delta completes**:
  accounts are processed sequentially (`loop.ts:23`), and within a delta the history
  pages and per-thread `getThreadFull` calls run sequentially
  (`src/main/sync/delta.ts:44`, `:88`), all awaited before `onNewMail`
  (`loop.ts:25`).
- An overlap guard skips a tick entirely if the previous pass is still running
  (`loop.ts:86`), stretching the effective interval to ~90s.
- Per-request retry backoff (`src/main/gmail/client.ts:57`) can add several seconds
  inside the awaited delta.

Worst case: ~45–90s from mail arriving on the server to a notification.

## Goal

Reduce notification latency to ~1–3s, without mail content ever passing through any
server component.

## Non-goals

- No change to how mail bodies/threads are fetched or stored — the delta sync
  (History API with the user's own token) remains the source of truth.
- No new OAuth scope: `users.watch` is covered by the existing `gmail.modify` scope
  (`src/main/auth/oauth.ts:13`). No user reconnect required.
- Not a public/multi-tenant service. Audience is a small, known team (Abovo).

## Constraints & decisions

- **Backend is required for real push.** A pure desktop client cannot receive
  Pub-Sub notifications: the topic/subscription belongs to the app's GCP project,
  and all users' notifications land on one topic and must be routed per user.
- **Relay lives in a separate repository** and is deployed to the team's own VPS.
  This design documents the whole system but scopes *implementation here* to the
  client-side integration; the relay gets its own repo and its own spec, with the
  WSS trigger contract (below) as the interface.
- **Relay carries only the trigger signal** (`{emailAddress, historyId}`), never
  mail content. All mail flows directly between client and Gmail with the user's
  own token.
- **Client calls `users.watch()`** (it already has `gmail.modify`), so the relay
  never holds user tokens.
- **Polling stays as a fallback** at a slower interval, plus a full sync on WS
  (re)connect, so the app degrades gracefully to today's behaviour if the relay or
  WebSocket is unavailable.
- **Relay-URL and Pub-Sub topic name are provided to the app via env** (build/runtime
  configuration), not hardcoded.

## Architecture

### Component 1 — GCP one-time setup (existing project)

- Enable Pub-Sub API; create topic (name via env, e.g. `gmail-push`).
- Grant `roles/pubsub.publisher` on the topic to
  `gmail-api-push@system.gserviceaccount.com` (lets Gmail publish).
- Create a **pull** subscription (e.g. `gmail-push-relay`) on the topic.
- Create a service account with `roles/pubsub.subscriber`; download a JSON key for
  the VPS.

### Component 2 — Relay service (separate repo, on the VPS)

- Node service using `@google-cloud/pubsub` (authenticated via the service account)
  that **streaming-pulls** the subscription. No public HTTPS webhook is needed
  because the relay pulls rather than being pushed to.
- WSS server (e.g. `ws`). A client connects and sends its Google **access token**;
  the relay verifies it via Google's tokeninfo endpoint, obtains the verified email
  address, and maps `email → socket`.
- On a Pub-Sub message `{emailAddress, historyId}`: find the socket for that email,
  send `{type:'sync', historyId}`, then ack the message. If no client is connected
  for that email, ack anyway — the client's fallback poll will catch up on next
  connect.
- The relay never receives or stores mail content.

**WSS trigger contract (interface to the separate relay repo):**

- Client → relay on connect: `{type:'auth', accessToken:'<google access token>'}`.
- Relay → client on accepted auth: `{type:'ready'}`; on rejection: close with a
  defined code.
- Relay → client on mailbox change: `{type:'sync', historyId:'<string>'}`.
- Transport: WSS; client initiates outbound (works behind NAT). Heartbeat
  ping/pong to detect dead connections.

### Component 3 — Client changes (Electron main process, this repo)

- New module `src/main/sync/push.ts`:
  - Opens a WSS connection to the relay (URL from env).
  - Authenticates with the account's Google access token (obtained via the existing
    token provider, `src/main/auth/token-provider.ts`).
  - Reconnects with exponential backoff; on each (re)connect triggers one immediate
    sync so nothing is missed while disconnected.
  - On a `sync` message, triggers a **per-account** delta tick.
- New method on `src/main/gmail/client.ts` to call `users.watch({ topicName,
  labelIds:['INBOX'] })`. Invoked per connected account at startup and re-armed
  every ~24h (watch expires ~7 days; daily renewal is comfortably safe).
- `startSyncLoop` (`src/main/sync/loop.ts`): change the default interval from 45s to
  a slower fallback (e.g. 300s). Keep `tickNow`; add a per-account tick entry point
  if the current all-account `tickNow` is too coarse for push triggers.
- **Included because it also helps independently:** in `src/main/sync/delta.ts`,
  emit the new-inbox notification *before* the sequential `getThreadFull` loop, and
  soften the `deltaTickRunning` overlap penalty so a push trigger is not stuck
  behind a slow refetch.

### Data flow

```
mail arrives → Gmail publishes {email, historyId} → Pub-Sub topic
  → relay streaming-pull → lookup email→socket → WSS {type:'sync'}
  → client push.ts → per-account tick → runDelta (History API, user's own token)
  → detect new INBOX message → new Notification() + badge update
```

## Error handling

- WS closes → exponential-backoff reconnect; the fallback poll covers the gap.
- `watch()` fails or expires → the next 24h renewal and the fallback poll cover it.
- Relay down → app degrades to polling only (today's behaviour, slightly slower).
- Token verification fails at the relay → connection refused (client logs, retries
  later with a fresh token).
- Duplicate triggers (push + poll both firing `runDelta`) are absorbed by the
  existing `deltaTickRunning` guard and the 60s notification dedup
  (`src/main/notify.ts:19`).

## Testing

- **Relay (separate repo):** unit tests for email→socket routing, token
  verification (mocked tokeninfo), and ack behaviour when the target client is
  offline.
- **Client:** `push.ts` reconnect/backoff and `sync`→tick handling; the `watch()`
  renewal timer; and the notify-before-refetch change in `delta.ts`.
- **Manual E2E:** send mail to a connected account and measure notification latency
  (< ~3s target).

## Delivery / scope

Two independently shippable parts:

- **A — Relay service + GCP setup** (separate repo). Built against the WSS trigger
  contract above.
- **B — Client integration** (this repo). Part B is partially useful even before A
  ships: the notify-before-refetch fix and fallback-poll tuning reduce latency on
  their own.

Each part gets its own spec → plan → implementation cycle. This document is the
system-level design; the implementation plan produced next covers **Part B** (client
integration) in this repo.
