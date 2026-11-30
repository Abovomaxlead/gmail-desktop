# Design: Gmail push relay service (Part A)

Date: 2026-07-16
Status: Approved (design), pending spec review
Repo: **separate** — `gmail-push-relay` (new repo, deployed on the Abovo am-dev-mothership host)
Relates to: `2026-07-15-gmail-push-notifications-design.md` (system design),
`2026-07-15-gmail-push-notifications-client.md` (Part B, client — shipped as PR #7)

## Problem

The system design for realtime notifications splits into two independently
shippable parts. **Part B** (the Electron client) is built and open as draft PR #7:
it opens one authenticated WSS connection per account, calls `users.watch()`, and on
each `{type:'sync'}` trigger runs an immediate per-account delta. What is missing is
**Part A** — the server component that actually receives Gmail's Pub/Sub
notifications and forwards the trigger to the right client.

A pure desktop client cannot subscribe to Pub/Sub directly: the topic and
subscription belong to the app's GCP project, and every user's notification lands on
one topic and must be routed to the one client that owns that mailbox. Part A is that
router.

## Goal

Deliver a small, single-purpose relay that:

- streaming-pulls the shared Pub/Sub subscription,
- accepts authenticated WSS connections from clients and maps verified
  `email → socket`,
- on each Pub/Sub notification forwards `{type:'sync'}` to the matching client(s),
- never receives, stores, or forwards mail content.

End-to-end target (with Part B): mail arriving on the server → desktop notification
in ~1–3s.

## Non-goals

- **No mail content.** The relay only carries the trigger signal. All mail flows
  directly between client and Gmail with the user's own token.
- **No user tokens at rest.** The relay verifies an access token at connect time to
  learn the email, then discards it. It never stores tokens and never calls the Gmail
  API itself — the client owns `users.watch()`.
- **Not multi-tenant / public.** Audience is the small, known Abovo team. A single
  relay instance with an in-memory routing table is sufficient; no clustering, no
  shared state store, no horizontal scaling.
- **No public HTTPS webhook.** The relay *pulls* from Pub/Sub, so it needs no
  inbound push endpoint for Google — only the outbound-initiated WSS from clients.

## Constraints & decisions

- **Language/runtime:** Node 20 + TypeScript, matching the client. Reuses the same
  `ws` library on the server side and Vitest for tests, so the two repos stay
  idiomatically aligned.
- **Pub/Sub access:** `@google-cloud/pubsub` streaming pull, authenticated by a
  dedicated service account with `roles/pubsub.subscriber`. The SA JSON key is
  mounted read-only into the container via `GOOGLE_APPLICATION_CREDENTIALS`.
- **Client identity:** verified by calling Google's `tokeninfo` endpoint with the
  access token the client sends. The relay requires `email_verified` and a present
  `email`, **and** that the email is on an `ALLOWED_EMAILS` allowlist (env). This is a
  private team service; the allowlist blocks any non-Abovo Google account even with an
  otherwise-valid token.
- **Wire protocol is fixed by the shipped client.** The relay is built against the
  exact frames the Part B client already sends and expects (see below) — the client
  is not going to change to match the relay.
- **TLS + routing via the mothership Traefik.** The relay speaks plain `ws://` on an
  internal port. It joins the host's **existing** `dev-network` and declares its host
  rule + service port through container **labels** (same pattern as the mothership's
  `pma`/`mailpit`). Traefik terminates TLS and transparently upgrades the WebSocket.
  TLS uses Traefik's **file-provider** cert (`tls=true`, **no ACME resolver** — the
  host loads a cert file, see `dev-infra/docker/dynamic.yml`); the relay owns no certs.
- **Deployment is Docker on the am-dev-mothership host**, as a standalone-tools
  project (`.webconfig.env` with `PROJECT_TYPE="tool"`). Image is **built on the
  host** (`build: .`); a single `docker-compose.yml` defines the `relay` service on
  `dev-network` (no bundled proxy — Traefik already runs). Router priority beats the
  Apache catch-all.
- **Production domain, not the dev wildcard.** `*.abovodevsites.nl` is local-dev
  only. The relay runs on a public host under its own real domain; that host's Traefik
  must serve a publicly-trusted cert for it (a deploy prerequisite, outside this repo).

## Wire protocol (interface to the Part B client — fixed)

Confirmed against the shipped client (`src/main/push/manager.ts`, `transport.ts`):

- **Client → relay**, exactly one frame, immediately on socket open:
  `{ "type": "auth", "accessToken": "<google access token>" }`.
  The client sends nothing else for the life of the socket.
- **Relay → client** on accepted auth: `{ "type": "ready" }`.
  *(The client does not block on this — it arms `watch()` and self-syncs on open
  regardless — but the relay sends it as an explicit accept signal and for
  observability.)*
- **Relay → client** on rejected auth: **close the socket** with a defined code:
  - `4401` — token invalid / unverified / tokeninfo failed.
  - `4403` — token valid but email not on the allowlist.
  - `4400` — first frame was malformed JSON or not a well-formed `auth` message.
- **Relay → client** on mailbox change:
  `{ "type": "sync", "historyId": "<string>" }`.
  *(The client triggers a per-account delta on `type:'sync'` and **ignores**
  `historyId`; it is included for forward-compatibility and logging only.)*
- **Heartbeat:** the relay pings each socket on an interval and terminates any socket
  that misses a pong, so dead connections behind NAT are reaped. The client's `ws`
  answers pings automatically.

**Robustness note:** the same email may connect from more than one machine, so the
routing table maps `email → Set<socket>` and a trigger fans out to all of them. A
frame that is not a well-formed first `auth` message closes the socket.

## Architecture

Small, single-purpose modules, each testable in isolation with an injected
dependency (fetch / pubsub client / timers) so no test touches the network:

- **`config.ts`** — read and validate env once, fail fast with a clear message if
  anything required is missing:
  - `PORT` — internal port the WSS/HTTP server listens on (e.g. `8080`).
  - `PUBSUB_SUBSCRIPTION` — pull subscription id (e.g. `gmail-push-relay`).
  - `GOOGLE_APPLICATION_CREDENTIALS` — path to the mounted SA key.
  - `ALLOWED_EMAILS` — comma-separated allowlist (normalised: trimmed, lower-cased).
  - `RELAY_DOMAIN` — the host Traefik routes (used in labels/docs; not required by
    the process itself).
  - `TOKENINFO_URL` — optional override of the Google tokeninfo endpoint, for tests.
  - `HEARTBEAT_MS` — optional, default 30000.
  - Produces a validated `RelayConfig`.

- **`registry.ts`** — pure in-memory routing table. `add(email, socket)`,
  `remove(socket)`, `socketsFor(email): socket[]`, `size()`. `email → Set<socket>`.
  No I/O, no timers — fully unit-testable.

- **`auth.ts`** — `verifyToken(accessToken): Promise<{ email: string } | null>`.
  Calls tokeninfo (injected `fetch`), requires `email_verified === 'true'` and a
  non-empty `email`, normalises it, checks membership in the allowlist. Returns the
  email on success, `null` on any failure. Distinguishes "bad token" from "not
  allowed" via a small result type so the server can pick the right close code.

- **`pubsub.ts`** — `startSubscriber(client, subscriptionId, onNotification): Stop`.
  Opens a streaming pull; for each message, base64-decodes `message.data` to
  `{ emailAddress, historyId }`, invokes `onNotification`, then **acks
  unconditionally** (even when no client is connected — the client's fallback poll
  covers the gap and we must not let the subscription back up). Malformed payloads are
  logged and acked (a poison message must not wedge the stream). The pubsub client is
  injected so tests use a fake.

- **`server.ts`** — wires an HTTP server that (a) upgrades WebSocket connections and
  (b) answers `GET /healthz` for the container/Traefik healthcheck. On each
  connection: enforce that the first frame is a valid `auth`, call `auth.verifyToken`,
  on success `registry.add` + send `ready`, on failure close with `4401`/`4403`. Runs
  the heartbeat interval (ping all, terminate the unresponsive). Exposes
  `broadcastSync(email, historyId)` which looks up sockets and sends the `sync` frame.
  On socket close, `registry.remove`.

- **`index.ts`** — composition root: load config → create pubsub client → create
  server → wire `startSubscriber(onNotification = ({emailAddress, historyId}) =>
  server.broadcastSync(emailAddress, historyId))` → start listening. Handles
  `SIGTERM`/`SIGINT`: stop the subscriber, close open sockets, close the server, exit
  0. Structured one-line logs for: startup/config summary (no secrets), auth
  accept/reject (with email + reason), notification received, sockets a trigger was
  routed to, ack, and shutdown.

## Data flow

```
mail arrives
  → Gmail publishes {emailAddress, historyId} to the Pub/Sub topic
  → relay streaming-pull receives the message
  → registry.socketsFor(emailAddress)
  → send {type:'sync', historyId} to each matching socket   (ack always)
  → client push manager → per-account delta tick (History API, user's own token)
  → new INBOX message detected → OS Notification + badge
```

## GCP one-time setup (runbook, done once by an admin)

Same GCP project the app already uses:

1. Enable the Pub/Sub API.
2. Create the topic (name via the app's existing `GMAIL_PUSH_TOPIC`, e.g.
   `projects/<proj>/topics/gmail-push`).
3. Grant `roles/pubsub.publisher` on that topic to
   `gmail-api-push@system.gserviceaccount.com` (lets Gmail publish).
4. Create a **pull** subscription on the topic (e.g. `gmail-push-relay`).
5. Create a service account with `roles/pubsub.subscriber`; download a JSON key for
   the host. This key is what the relay container mounts.

No new OAuth scope is involved — `users.watch` (called by the client) is covered by
the client's existing `gmail.modify` scope.

## Deployment

**Container:** multi-stage `Dockerfile` — build stage compiles TS to `dist/`, runtime
stage is a slim Node image running `node dist/index.js` as a **non-root** user, with
`GOOGLE_APPLICATION_CREDENTIALS` pointing at the read-only-mounted key.

**Compose (`docker-compose.yml`) — standalone-tools project on the mothership host:**

Follows `dev-infra/docker/templates/standalone-tools` with two deliberate deviations
(the relay is a long-lived public service, not a dev shell): the container **runs the
relay** (`build:` our image + its `CMD`) instead of `sleep infinity`, and it **adds
Traefik labels** so it gets a domain — as the mothership's own `pma`/`mailpit` do.

- One `relay` service, **built on the host** (`build: .`); no proxy bundled — the
  mothership Traefik already fronts the host.
- Joined to the **external** `dev-network` (`external: true`, `name: dev-network`);
  `extra_hosts: host.docker.internal:host-gateway`.
- **No published host ports** — Traefik reaches it over `dev-network`.
- Traefik configuration via **labels**:
  - `traefik.enable=true`,
  - router `Host(\`${RELAY_DOMAIN}\`)`,
  - `entrypoints=websecure`,
  - `tls=true` (**no** `certresolver` — file-provider cert),
  - `priority=100` (beats the Apache catch-all `HostRegexp(.+)`),
  - `services...loadbalancer.server.port=${PORT}`.
  Traefik terminates TLS and upgrades the WebSocket transparently — no relay-side
  cert handling and no extra label needed for WS.
- `container_name: ${PROJECT_NAME}-relay-1`, `restart: unless-stopped`.
- `env_file: .env`; SA key mounted read-only (`./secrets/sa.json:/secrets/sa.json:ro`).
- Container `healthcheck` hits `GET /healthz`.
- Runs as the image's own non-root `node` user (no `user:` override / source mount —
  it only mounts a read-only secret, nothing host-owned to write).

**Config surface:** `.webconfig.env` (`PROJECT_NAME`, `PROJECT_TYPE="tool"`) for the
mothership `pu`/`rebuild` tooling, a committed `.env.example` documenting every
variable, and a `README` covering the GCP runbook, the production-domain + cert
prerequisite, and how to place the SA key. Actual `.env` and `secrets/` are
git-ignored.

## Error handling

- **WSS drops** → the client reconnects with backoff (Part B) and re-auths; the relay
  simply re-adds it to the registry on the new socket.
- **Malformed / non-auth first frame** → close the socket; log and move on.
- **tokeninfo failure / unverified / not on allowlist** → close `4401` / `4403`; the
  client logs and retries later with a fresh token.
- **No client connected for an incoming notification** → ack anyway; the client's
  next fallback poll (or its on-reconnect catch-up sync) covers it.
- **Malformed Pub/Sub payload** → log and ack (do not wedge the stream).
- **Pub/Sub stream error** → the `@google-cloud/pubsub` client reconnects the stream;
  transient gaps are covered by the client fallback poll.
- **Relay down entirely** → the client degrades to polling only (today's behaviour,
  slightly slower). No mail is lost.
- **Duplicate notifications** (Pub/Sub at-least-once, or push + poll both firing) →
  harmless: the client's existing in-flight delta guard and 60s notification dedup
  absorb them.

## Testing

Unit tests, no live network (deps injected):

- **registry** — add/remove, `socketsFor` returns only matching sockets, multiple
  sockets per email, remove cleans up empty sets.
- **auth** — accept (verified + allowlisted); reject on unverified, missing email,
  tokeninfo non-200, and email-not-on-allowlist; email normalisation
  (case/whitespace). Mocked `fetch`.
- **pubsub** — decodes base64 payload and calls `onNotification` with parsed fields;
  acks on success; acks (and logs) on malformed payload; acks when the callback finds
  no socket. Fake pubsub client.
- **server** — first-frame-must-be-auth enforcement; accept path (registry add +
  `ready` sent); reject paths send the right close code; `broadcastSync` fans out only
  to matching sockets and skips unknown emails; heartbeat terminates a socket that
  never pongs (fake timers); `/healthz` returns 200.

**Manual E2E** (documented, requires the GCP setup + a running client): send mail to a
connected account, confirm a desktop notification in < ~3s.

## Delivery / scope

This spec covers **Part A only** (the relay repo + GCP setup). It is built against the
already-shipped Part B client contract and is independently deployable. The
implementation plan produced next breaks Part A into TDD tasks (config → registry →
auth → pubsub → server → composition → Docker/compose/docs).
