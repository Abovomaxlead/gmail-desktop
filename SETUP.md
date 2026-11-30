# Google Cloud / Workspace setup guide

This covers **only the Google Cloud project and Workspace admin console
configuration** for gmail-native. Deploying and running the relay itself (host,
Docker, TLS, `.env`) is done separately on the server and is **not** part of
this guide.

## 1. Create or select the project

Project picker (top bar in https://console.cloud.google.com) → **New Project**
(or pick the existing company project). Note the **Project ID** — you'll use
it as `<PROJECT_ID>` everywhere below.

## 2. Enable the required APIs

- **Gmail API** → https://console.cloud.google.com/apis/library/gmail.googleapis.com → **Enable**
- **Cloud Pub/Sub API** → https://console.cloud.google.com/apis/library/pubsub.googleapis.com → **Enable**
- **People API** → https://console.cloud.google.com/apis/api/people.googleapis.com → **Enable**
- **Admin SDK API** → https://console.cloud.google.com/marketplace/product/google/admin.googleapis.com → **Enable**
- **Admin SDK API** → https://console.cloud.google.com/marketplace/product/google/calendar-json.googleapis.com → **Enable**

## 3. Google Auth Platform *(for user sign-in — replaces the old "OAuth consent screen")*

In the Cloud console sidebar go to **APIs & Services → OAuth consent screen** — it now has its own
tabs: **Overview, Branding, Audience, Clients, Data Access, Verification
Center, Settings**. The four that matter here:

1. **Branding** (https://console.cloud.google.com/auth/branding) — App name,
   user-support email, developer contact email. If you see "Google Auth
   Platform not configured yet," click **Get started** first; it walks you
   through Branding → Audience → Contact info → Create.
2. **Audience** (https://console.cloud.google.com/auth/audience) — User type:
   **Internal** (company Workspace only → no Google verification needed, no
   test-user cap, no unverified-app warning).
3. **Data Access** (https://console.cloud.google.com/auth/scopes) — **Add or
   remove scopes** → add these three (exactly what the app requests):
   - `https://www.googleapis.com/auth/gmail.modify`
   - `https://www.googleapis.com/auth/gmail.settings.basic`
   - `https://www.googleapis.com/auth/directory.readonly`

   Save. Since the app is **Internal**, these scopes aren't shown on a public
   consent screen and don't need Google verification/CASA review.

## 4. OAuth client → `oauth.client.json` *(for user sign-in)*

Creating the client is now its own tab, separate from Branding/Audience/Data
Access: **API & Services > OAuth Consent screen → Clients** (https://console.cloud.google.com/auth/clients)
→ **+ Create client**:

1. Application type: **Desktop app** (the app uses a loopback `127.0.0.1`
   redirect + PKCE — no fixed redirect URI needs to be registered).
2. Name it (e.g. "gmail app-1"). **Create**.
3. On the client's row/detail page, get the **Client ID** and **Client
   secret** (download the JSON, or copy them from the detail view — the list
   view only shows a truncated Client ID). These become `oauth.client.json`:
   ```json
   { "clientId": "…apps.googleusercontent.com", "clientSecret": "…" }
   ```

## 5. Pub/Sub topic + Gmail publish grant *(for push notifications)*

1. **Pub/Sub → Topics → Create topic**
   (https://console.cloud.google.com/cloudpubsub/topic/list) → Topic ID
   `gmail-push`. Full name: `projects/<PROJECT_ID>/topics/gmail-push`.
2. Open topic `gmail-push` → **Permissions / Add principal**:
   - New principal: `gmail-api-push@system.gserviceaccount.com`
   - Role: **Pub/Sub Publisher**

   This is a Google-owned service account that Gmail uses to deliver
   `users.watch()` notifications. **Without this grant, `users.watch()` calls
   fail** and no notifications are ever published.
3. **Pub/Sub → Subscriptions → Create subscription** → ID `gmail-push-relay`,
   topic `gmail-push`, delivery type **Pull**. (The relay you set up on the
   server will read from this subscription.)

## 6. Service account + key for the relay

**IAM & Admin → Service Accounts → Create service account**
(https://console.cloud.google.com/iam-admin/serviceaccounts):

1. Name `gmail-push-relay` → Create and continue.
2. Role: **Pub/Sub Subscriber** → Done.
3. Open the account → **Keys → Add key → Create new key → JSON** → download.
   This JSON key is handed to the relay when you set it up on the server.
   **Treat it as a secret** — it grants only `pubsub.subscriber` (least
   privilege; it cannot read mail).

## Shortcut for steps 2, 5, 6

```bash
gcloud auth login
PROJECT_ID=<PROJECT_ID> bash scripts/gcp-setup.sh   # enables APIs + creates topic/subscription/SA key
```

## 7. Gmail forwarding via domain-wide delegation (Workspace admin task)

Needed only if gmail-native must create Gmail **forwarding addresses**
programmatically. Estimated time: ~15 minutes, plus up to 24 h for the
authorization to propagate.

### Why this is needed

Google restricts the `users.settings.forwardingAddresses.create` API call to
**service accounts that have been granted domain-wide delegation** — a normal
user sign-in cannot do it, no matter which scopes it has.

This is a **separate service account** from the relay's (step 6 above) and
from the desktop app's OAuth client (step 4 above): it exists specifically to
call the forwarding-address API on behalf of domain users. It can live in the
**same Google Cloud project** as everything else (a separate project is *not*
required) — "separate" here refers to the service **account**, not the
project, and keeping it a dedicated account just limits the blast radius of
its key.

### Step 1 — Create a service account and key (Google Cloud console)

1. Go to **console.cloud.google.com** and select the project you already use
   (a new project is not needed). The **Gmail API** is already enabled in
   step 2 above.
2. Go to **IAM & Admin → Service Accounts → Create service account**
   (https://console.cloud.google.com/iam-admin/serviceaccounts). Give it a
   name (e.g. `gmail-forwarding`) and click **Done**.
3. Open the new service account → **Keys** tab → **Add key → Create new key →
   JSON → Create**. A JSON key file downloads.
   - ⚠️ This is the **only copy** — Google cannot re-issue it. Store it in a
     secure secret store. Do **not** email it or commit it to code.
4. On the service account page, click **Show advanced settings** and, under
   **Domain-wide delegation**, copy the **Client ID** (a long numeric value).
   It is needed in Step 2.

### Step 2 — Authorize the Client ID (Admin console)

1. Go to **admin.google.com** (signed in as super admin).
2. **Menu → Security → Access and data control → API controls** (direct link:
   https://admin.google.com/ac/owl/domainwidedelegation).
3. Under **Domain-wide delegation**, click **Add new**.
4. **Client ID:** paste the numeric Client ID from Step 1.4.
5. **OAuth scopes:** enter exactly this one scope:
   ```
   https://www.googleapis.com/auth/gmail.settings.sharing
   ```
6. Click **Authorize**.

Changes can take up to **24 hours** to propagate (usually much faster).

### Security notes

- With domain-wide delegation, this key can act as **any user** in the domain
  for the authorized scope — treat it like a master credential. Keep it
  **server-side only**; it must never be placed in the desktop app or on user
  machines.
- Grant **only** the single scope listed above. Do not add broader scopes such
  as `https://mail.google.com/`.

## 8. Delegated mailboxes via domain-wide delegation (Workspace admin task)

Like section 7, this is a **Workspace super administrator** task. It's needed
only if gmail-native must let users open mailboxes that have been **delegated
to them** (via Gmail's "grant access to your account" feature) directly
inside the app.

### Why this is needed

Gmail's web-UI delegation does **not** extend to the Gmail API, so a
delegate's own login cannot reach the shared mailbox programmatically
(`userId=<other-email>` → denied). The only supported path is a **service
account with domain-wide delegation (DWD)**, authorized by a super admin —
the same mechanism as section 7, but for a different purpose and
(recommended) a separate service account.

There is also no "which mailboxes are delegated to me?" API. Discovery
therefore:

- enumerates the domain's users with the **Admin SDK Directory API**
  (`users.list`), then
- for each mailbox, calls the Gmail API `users.settings.delegates.list` and
  keeps only the mailboxes whose delegate list contains the requesting user.

Both **Gmail API** and **Admin SDK API** must be enabled and authorized for
the service account. Enumerating users is why a **super-admin subject**
(impersonated for Directory reads only) is needed — only an admin can list
the domain's users.

### Step 1 — Enable the required APIs

In the **same** Google Cloud project you already use, make sure both are
enabled (both are also listed in step 2, so they are likely already on):

- **Gmail API** → https://console.cloud.google.com/apis/library/gmail.googleapis.com → **Enable**
- **Admin SDK API** → https://console.cloud.google.com/apis/library/admin.googleapis.com → **Enable**

### Step 2 — Create the service account and key

In **IAM & Admin → Service Accounts**
(https://console.cloud.google.com/iam-admin/serviceaccounts):

1. Create a **service account** dedicated to this delegation feature (keep it
   separate from the relay's account in step 6 and, if practical, from the
   forwarding account in section 7).
2. Open it → **Keys → Add key → Create new key → JSON**. This JSON key is
   handed **only** to the token-broker's secret store — never committed, never
   shipped to desktop clients.
3. On the service account page, expand **Show advanced settings** and copy the
   **Client ID** (numeric "Unique ID" / OAuth client ID) for the next step.

### Step 3 — Authorize domain-wide delegation (Admin console)

In **Admin console → Security → Access and data control → API controls →
Domain-wide delegation** (direct link:
https://admin.google.com/ac/owl/domainwidedelegation) → **Add new**, register
the service account's **Client ID** with exactly these scopes:

| Scope | Purpose |
|-------|---------|
| `https://www.googleapis.com/auth/admin.directory.user.readonly` | List the domain's users (discovery). Impersonated as the super-admin subject. |
| `https://www.googleapis.com/auth/gmail.settings.basic` | Read `delegates.list` per mailbox. **Cannot read mail** — bounds the blast radius of the discovery sweep. |
| `https://www.googleapis.com/auth/gmail.modify` | Read and send from a **confirmed** delegated mailbox. Requested only after delegation is verified. |
| `https://www.googleapis.com/auth/gmail.settings.sharing` | *Only if* this same key also serves the section 7 forwarding feature. Otherwise omit. |

Notes:
- You must be signed in as a **super administrator** to add or edit this entry.
- `gmail.modify` is a Google **restricted** scope, but internal DWD authorized
  by your own domain's admin does **not** require Google's public
  restricted-scope security assessment.
- The narrowest scope is requested per operation: `settings.basic` for
  discovery and delegate checks, `gmail.modify` only once a mailbox is
  confirmed.

### Step 4 — Designate the super-admin subject for Directory reads

Directory `users.list` must run **impersonating a user who can list the
domain** — i.e. an admin. Provide the email of the **super-admin subject** to
impersonate for Directory calls (manage admins at
https://admin.google.com/ac/roles). Gmail calls, by contrast, impersonate the
individual mailbox owner.

### Propagation

As with section 7, DWD changes can take **up to 24 hours** to propagate.

### Security notes

- **Key isolation.** The service-account JSON key lives only in the
  server-side secret store — never on a user's machine, never in the repo.
- **Least privilege.** Discovery uses a settings-only token that cannot read
  mail; full `gmail.modify` tokens are short-lived and issued only for
  confirmed mailboxes.
- **Rotate** the service-account key on your normal schedule.

## What this produces (and where each value goes)

| Value | From | Used for |
|---|---|---|
| `oauth.client.json` (`{clientId, clientSecret}`) | Step 4 | desktop app sign-in |
| `GMAIL_PUSH_TOPIC` = `projects/<PROJECT_ID>/topics/gmail-push` | Step 5 | desktop app (push) |
| Relay service-account key (JSON) | Step 6 | the relay (set up separately on the server) |
| `PUBSUB_SUBSCRIPTION` = `gmail-push-relay` | Step 5 | the relay (set up separately on the server) |
| Forwarding service-account key + Client ID | Step 7 | forwarding-address feature backend |
| Delegated-mailboxes service-account key + Client ID | Step 8 | token-broker backend |
| Super-admin subject email | Step 8 | token-broker config |

> `oauth.client.json` and any service-account keys should never be committed
> to git.

## Troubleshooting

| Symptom | Likely cause / fix |
|---|---|
| Push notifications never arrive | The topic is missing the **Pub/Sub Publisher** grant for `gmail-api-push@system.gserviceaccount.com` (step 5.2). |
| `forwardingAddresses.create` calls fail with a permission error | Domain-wide delegation (section 7) not yet authorized, wrong scope entered, or authorization hasn't propagated yet (wait up to 24 h). |
| Delegated mailboxes don't show up / `delegates.list` or `users.list` calls fail | Domain-wide delegation (section 8) not yet authorized, missing `admin.directory.user.readonly` or `gmail.settings.basic` scope, wrong super-admin subject configured for Directory impersonation, or authorization hasn't propagated yet (wait up to 24 h). |
