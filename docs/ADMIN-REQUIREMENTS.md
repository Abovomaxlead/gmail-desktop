# gmail-native — Wat ik nodig heb van de beheerder (project scope over alle branches)

_Doel: dit is de complete lijst van alles wat de Google Workspace-/Google Cloud-beheerder
moet aanleveren of goedkeuren, zodat ik alle configuratie (`oauth.client.json`, env-vars,
service-account-keys) in het project kan invullen. Gegroepeerd per onderdeel; onderaan een
tabel "wat vul ik waar in"._

---

## 0. Eén Google Cloud-project (basis voor alles)

Alle onderdelen hangen aan één GCP-project (bv. `gmail-native`). Nodig van beheerder:

- [ ] **GCP-project** aangemaakt (of ik krijg rechten om er zelf één te maken onder het
      Workspace-org). Lever aan: **Project ID** (bv. `gmail-native-4711`).
- [ ] **API's ingeschakeld** in dat project:
  - Gmail API
  - Google Calendar API  _(calendar-pane branch)_
  - Google Drive API  _(drive-attachments feature)_
  - Admin SDK API (Directory)  _(delegated mailboxes)_
  - People / Contacts API of Directory API  _(directory-autocomplete)_
  - Cloud Pub/Sub API  _(push notifications)_

---

## 1. Basis-OAuth (nodig voor de app zelf — `main`) 

> **Status:** `oauth.client.json` bestaat al in de repo-root met een werkende Desktop-app
> Client ID + secret — de basis-OAuth is dus al geregeld. Punt: in **Testing**-modus
> verlopen refresh-tokens na **7 dagen** (app vangt dit op als `reconnect_needed`). Voor
> productie (geen 7-daagse reconnect) moet de beheerder de app op **Internal** of
> **gepubliceerd + geverifieerd** zetten. Onderstaande stappen zijn dus alleen relevant
> als er een nieuwe client nodig is of naar productie wordt gegaan.

De desktop-app doet OAuth (authorization-code + PKCE, loopback op `127.0.0.1` — er hoeft
**geen vaste redirect-URI** geregistreerd te worden). Nodig:

- [ ] **OAuth consent screen** geconfigureerd: User type **External** (of Internal als
      alleen abovomaxlead.nl), app-naam `gmail-native`, support-e-mail + contact.
- [ ] **OAuth client ID** van type **Desktop app** → levert **Client ID**
      (`…apps.googleusercontent.com`) + **Client secret** (`GOCSPX-…`).
- [ ] **App vertrouwen in Workspace** (Admin console → Security → API controls →
      **App access control**): markeer de OAuth-app als **Trusted**, anders kunnen
      abovomaxlead.nl-gebruikers geen consent geven / worden geblokkeerd.

### OAuth-scopes die op het consent screen / de allowlist moeten staan

| Scope | Type | Voor welke feature |
|---|---|---|
| `gmail.modify` | sensitive | alle mailfuncties (lezen, labels, sturen) — **basis** |
| `gmail.settings.basic` | sensitive | instellingen-tabs (vakantie, filters, handtekening, imap/pop) |
| `directory.readonly` | sensitive | directory-autocomplete (vereist **People API** aan + directory-sharing ON) |
| `gmail.settings.sharing` | **restricted** | auto-forwarding instellen (mail-forwarding branch) |
| `admin.directory.user.readonly` | **restricted, admin-only** | delegated mailboxes: domein doorzoeken |

> **Let op restricted scopes:** `drive`, `gmail.settings.sharing` en
> `admin.directory.user.readonly` vereisen — als de app ooit gepubliceerd wordt (buiten
> "Testing") — Google-verificatie + een CASA security-assessment. Zolang de app in
> **Testing** staat (verloopt refresh-tokens na 7 dagen) of de beheerder de app als
> **Trusted** in Workspace zet, is dat traject niet nodig. **Vraag de beheerder welke
> route we nemen** (Testing/allowlist vs. volledige publicatie).

---

## 2. Delegated mailboxes / gedeelde postvakken (Domain-Wide Delegation)

Nodig alleen voor het delegated-accounts / token-broker onderdeel. De Gmail API kan
alléén bij een ander postvak via een **service account met domain-wide delegation (DWD)**,
en dat moet een **super admin** in de Admin console autoriseren.

- [ ] **Service account** aangemaakt in het GCP-project, met DWD ingeschakeld → levert
      **SA-e-mail** + **Client ID (numeriek, OAuth2 client ID van de SA)**.
- [ ] **JSON-key** van die service account (wordt in de secret-store van de token-broker
      backend gezet — nooit in de app of git).
- [ ] **Super admin autoriseert de Client ID** in Admin console → Security → API controls →
      **Domain-wide delegation**, met exact deze scopes:
  - `https://www.googleapis.com/auth/admin.directory.user.readonly`
  - `https://www.googleapis.com/auth/gmail.settings.basic`
  - `https://www.googleapis.com/auth/gmail.modify`
- [ ] **Super-admin subject-e-mail** die de broker impersoneert voor directory-listing
      (bv. een dedicated admin-account).
- [ ] Bevestiging van het **domein** (`hd`) dat we verwachten: `abovomaxlead.nl`.

> **Goed nieuws:** DWD *binnen je eigen domein* vereist **geen** Google restricted-scope
> security-assessment (CASA). **Let op:** DWD-wijzigingen kunnen **tot 24 uur** duren om te
> propageren.
>
> Dit vereist ook een **token-broker backend** (moet nog gebouwd/gedeployed worden — de
> app praat nooit rechtstreeks met de SA-key). De deployment-target (host, secret-store,
> TLS) is nog een **open beslissing** die je met de infra-eigenaar moet vastpinnen.
> Volledige beheerder-instructies staan al in de branch:
> `docs/delegated-mailboxes/README.md` (worktree `delegated-accounts-spec`).

---

## 3. Push-notificaties (Gmail → Pub/Sub → relay → app)

Nodig voor realtime notificaties i.p.v. 45s-polling. Twee stukken: Pub/Sub-config in GCP
+ een relay-service op een publieke host.

### 3a. Pub/Sub (in hetzelfde GCP-project)

- [ ] **Topic** aangemaakt, bv. `gmail-push` → volledige naam
      `projects/<PROJECT_ID>/topics/gmail-push`.
- [ ] Rol **`roles/pubsub.publisher`** op dat topic verleend aan de systeemaccount
      **`gmail-api-push@system.gserviceaccount.com`** (zodat Gmail mag publiceren).
- [ ] **Pull-subscription** aangemaakt op het topic, bv. `gmail-push-relay`.
- [ ] **Service account** met rol **`roles/pubsub.subscriber`** + **JSON-key**
      (voor de relay-service).

### 3b. Relay-deployment (publieke host)

- [ ] **Publieke host + DNS**: een echt domein (`RELAY_DOMAIN`) dat naar de host wijst.
      `*.abovodevsites.nl` is alléén lokaal-dev; clients verbinden vanaf het open internet.
- [ ] **Publiek vertrouwd TLS-certificaat** voor dat domein, geladen via Traefik
      file-provider (geen self-signed — WSS vanaf desktop faalt anders).
- [ ] Draait als **Docker-compose "tool"-project** op de am-dev-mothership (Traefik draait
      daar al). Zie relay-plan / relay-design specs.

---

## 4. Wat vul ik waar in (mapping)

| Waarde van beheerder | Waar in het project |
|---|---|
| Client ID + Client secret (desktop) | `oauth.client.json` in repo-root: `{ "clientId": "…", "clientSecret": "…" }` |
| GCP Project ID | in de Pub/Sub topic-naam + relay-config |
| Pub/Sub topic (volledige naam) | client env **`GMAIL_PUSH_TOPIC`** = `projects/<id>/topics/gmail-push` |
| Relay WSS-URL | client env **`GMAIL_PUSH_RELAY_URL`** = `wss://<RELAY_DOMAIN>` |
| Pub/Sub subscription-id | relay env **`PUBSUB_SUBSCRIPTION`** = `gmail-push-relay` |
| Subscriber-SA JSON-key (pad) | relay env **`GOOGLE_APPLICATION_CREDENTIALS`** |
| Toegestane e-mails | relay env **`ALLOWED_EMAILS`** (komma-gescheiden) |
| Relay-domein | relay env **`RELAY_DOMAIN`** (+ optioneel `PORT`) |
| DWD SA-key (JSON) | secret-store van de **token-broker backend** (niet in app/git) |
| DWD super-admin subject | token-broker config |

> `oauth.client.json` en `.env` staan in `.gitignore` — nooit committen.

---

## 4b. Branches zonder beheerder-afhankelijkheid (geen actie nodig)

- **`label-copy-to-account`** — hergebruikt bestaande per-account `gmail.modify`; enige eis is
  dat het tweede account al normaal via OAuth is verbonden.
- **`filtered-inboxes`** — lokale UI/filter-feature, geen externe afhankelijkheid.
- **`notif-backlog-marketing-fix`** / **`context-menus`** — desktop-notificaties/badges en
  rechtermuismenu's; geen scope/API/beheerder nodig.

---

## 5. Snelle "vraag aan beheerder"-samenvatting

1. Een **GCP-project** + de 6 API's hierboven ingeschakeld (of rechten zodat ik dit zelf doe).
2. Een **OAuth desktop client** → Client ID + secret, en de OAuth-app als **Trusted**
   gemarkeerd in Workspace, met de 7 scopes uit §1 goedgekeurd.
3. Voor gedeelde postvakken: een **service account met DWD**, de **Client ID geautoriseerd**
   in de Admin console met de 3 scopes uit §2, + **JSON-key** en een **super-admin subject**.
4. Voor push: **Pub/Sub topic + subscription**, publisher-rol voor
   `gmail-api-push@system.gserviceaccount.com`, een **subscriber-SA + key**, en een
   **publiek domein met geldig TLS-cert** voor de relay.
