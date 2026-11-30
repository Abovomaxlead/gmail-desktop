# Duidelijke melding wanneer een Google-account opnieuw gekoppeld moet worden

**Datum:** 2026-07-29
**Status:** goedgekeurd, klaar voor implementatieplan

## Probleem

Wanneer Google het refresh token van een account intrekt of laat verlopen, merkt de
gebruiker dat vrijwel niet. De detectie werkt al — maar de app zwijgt erover:

- `src/main/auth/token-provider.ts:54-58` vangt `invalid_grant`, zet het account op
  `reconnect_needed` en broadcast `{ scope: 'accounts' }`.
- De sync-loop (`src/main/sync/loop.ts`) filtert op `connectionState === 'connected'`
  en slaat het account daarna stil over. Mail stopt met bijwerken, zonder uitleg.
- De enige zichtbare indicatie is een amber stip plus `Reconnect`-knop **binnen de
  account-dropdown** (`src/renderer/src/components/AccountSwitcher.tsx`), die je zelf
  moet openen.
- De ooit bedoelde header-status-pill (`src/renderer/src/lib/connectionPill.ts`) staat
  volledig uitgecommentarieerd en doet niets.

Daarnaast is de reconnect zelf onbetrouwbaar: de knop hergebruikt `accounts:add`
(`src/main/ipc.ts:189`) zonder `login_hint`. Google toont de accountkiezer; kiest de
gebruiker daar een ander adres, dan wordt via `upsertAccount` stilletjes een **tweede
account** toegevoegd en blijft het kapotte account kapot.

## Doel

De gebruiker kan niet missen dat een account opnieuw gekoppeld moet worden, en de
reconnect-actie herstelt gegarandeerd het bedoelde account of faalt zichtbaar.

## Ontwerp

### 1. Detectie — onveranderd

Er is geen backend-detectiewerk nodig. Start de app terwijl de koppeling al weg is,
dan staat het account nog op `connected`, draait de eerste sync alsnog een
token-refresh, en volgt `invalid_grant` → `reconnect_needed` binnen seconden na
opstarten. De bestaande code in `token-provider.ts` blijft ongewijzigd.

### 2. Blokkerende modal — `ReconnectDialog.tsx` (nieuw)

Overlay met dezelfde shell als `src/renderer/src/components/ShortcutSettingsModal.tsx`:
fixed backdrop, click-outside, capture-phase Escape zodat de globale
keydown-router in `App.tsx` de toets niet ziet.

Inhoud:

- Kop die zegt dat het account niet meer verbonden is.
- Uitleg van het gevolg: mail wordt niet bijgewerkt en verzenden mislukt.
- Eén regel per losgekoppeld account, elk met een eigen **Opnieuw verbinden**-knop.
- Eén **Later**-knop die de modal sluit.

**Herhaalgedrag.** `App.tsx` houdt per app-run een set account-id's bij waarvoor al
gevraagd is (in-memory state, *niet* in de db). De modal opent automatisch zodra er
een `reconnect_needed`-account is dat nog niet in die set zit. **Later** voegt de
huidige losgekoppelde accounts aan de set toe. Valt er daarna een *ander* account weg,
dan opent de modal opnieuw voor dat account. Bij herstart is de set leeg, dus de modal
komt weer één keer.

### 3. Permanente balk — `ReconnectBar.tsx` (nieuw)

Amber strip, qua opbouw gemodelleerd op `PaneFallbackBanner` (`App.tsx:1881`), maar in
de **normale document-flow** in plaats van `fixed`, zodat hij de content omlaag duwt
en nooit iets overlapt. Gemount als eerste kind van de hoofdkolom, boven
`<AccountSwitcher>`.

- **Geen sluitknop.** De balk verdwijnt alleen wanneer geen enkel account meer op
  `reconnect_needed` staat.
- De balk hangt puur aan de accountstate, niet aan de modal: hij is dus ook al zichtbaar
  terwijl de modal open staat, en blijft staan zodra je **Later** kiest.
- Eén losgekoppeld account: adres + **Opnieuw verbinden**.
- Meerdere: aantal-tekst plus een knop die de modal heropent.

### 4. Gerichte reconnect

**`src/main/auth/pkce.ts`** — `buildAuthUrl` krijgt een optionele `loginHint`. Is die
gezet, dan komt `login_hint` in de query. `prompt: 'consent'` blijft staan: dat is
nodig om een nieuw refresh token te krijgen.

**`src/main/auth/oauth.ts`** — `runAuthFlow(cfg, loginHint?)` geeft de hint door.

**`src/main/ipc.ts`** — nieuwe handler `accounts:reconnect(accountId)`, naast het
bestaande `accounts:add`:

1. Zoek het verwachte e-mailadres van `accountId` in de db. Bestaat het account niet,
   dan een fout.
2. Start de auth-flow met dat adres als `login_hint`.
3. Vergelijk `fetchProfileEmail(accessToken)` case-insensitief met het verwachte adres.
4. **Match** → `upsertAccount` (state wordt `connected`), evict `clients`,
   `settingsClients`, `providers` en de directory-cache — precies zoals `accounts:add`
   doet — en broadcast `{ scope: 'accounts' }`. Retourneert `{ ok: true }`.
5. **Mismatch** → **niets opslaan.** Retourneert `{ ok: false, expected, actual }`. Het
   kapotte account blijft `reconnect_needed`; er komt geen tweede account bij.

De modal toont bij een mismatch dat het verkeerde adres gekozen is, met welke twee
adressen het betreft, en een **Opnieuw proberen**-knop. Wil de gebruiker écht een nieuw
account toevoegen, dan is daar de bestaande "Account toevoegen"-knop voor.

Klapt de flow zelf om — gebruiker breekt af in de browser, de loopback-server
time-out van 5 minuten verstrijkt, of Google geeft een fout — dan blijft de db
onaangeroerd en toont de modal een algemene mislukt-melding met dezelfde **Opnieuw
proberen**-knop. De modal sluit dus niet vanzelf bij een mislukking.

Zijn er meerdere losgekoppelde accounts en herstelt er één, dan verdwijnt alleen die
regel; de modal blijft open voor de rest.

`accounts:add` blijft ongewijzigd. De typing in `src/preload` en de renderer-`api`
wordt uitgebreid met `reconnectAccount`.

### 5. Pure helpers

Om de modal-logica testbaar te houden zonder DOM, komen twee pure functies in
`src/renderer/src/lib/`:

- welke accounts losgekoppeld zijn, gegeven de accountlijst;
- of de modal moet openen, gegeven de accountlijst en de al-gevraagde id-set.

`App.tsx` doet daarna alleen nog het aan/uit zetten van state.

### 6. Localisatie

Nieuwe keys in **zowel** `src/renderer/src/i18n/en.ts` als `nl.ts`, conform de
`localizing-ui-strings`-skill: modal-titel, modal-body, later, balk-tekst voor één en
voor meerdere accounts, verkeerd-accountwaarschuwing, opnieuw proberen, en de algemene
mislukt-melding voor een afgebroken of gefaalde flow. `common.reconnect` wordt
hergebruikt. De bestaande
`reconnect.message` is scope-specifiek (ontbrekende `gmail.settings.basic`-scope) en
blijft ongemoeid.

### 7. Tests

Vitest, naast de bestaande suite die groen moet blijven:

- `buildAuthUrl`: `login_hint` staat in de URL mét hint, en ontbreekt zonder hint.
- `accounts:reconnect` bij match: state wordt `connected`.
- `accounts:reconnect` bij mismatch: retourneert de foutvorm, en de db is
  **onveranderd** — geen nieuwe accountrij, state blijft `reconnect_needed`.
- De twee pure helpers: losgekoppelde accounts en de open-de-modal-beslissing,
  inclusief het geval "Later geklikt, daarna valt een ander account weg".

## Buiten scope

- Geen OS-/Windows-notificatie.
- `connectionPill.ts` blijft uitgeschakeld; de balk vervangt dat idee.
- Geen wijzigingen aan sync-retry of backoff.
- Geen wijziging aan hoe de scope-specifieke `ReconnectBanner` in settings werkt.
