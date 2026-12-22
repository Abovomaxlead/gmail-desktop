# Changelog

All notable changes to Gmail Desktop are documented here. This project adheres
to [Semantic Versioning](https://semver.org/).

## [1.0.6] — 2026-12-22

### Opgelost
- **Eigen accounts op @maxlead.com die nog niet gekoppeld zijn, worden nu gevraagd om te
  koppelen.** In 1.0.5 stond daarvoor per abuis @maxlead.nl.

## [1.0.5] — 2026-12-22

### Gewijzigd
- **Eigen accounts op @abovomaxlead.nl, @media.nl en @maxlead.nl die nog niet gekoppeld zijn,
  worden gevraagd om opnieuw te koppelen,** ook direct na een eerste installatie. Dit herstelt
  1.0.4, waarin je voor een nooit gekoppeld account geen melding kreeg.
- **Andere accounts, zoals een privé-Gmail, worden niet gevraagd te koppelen.** Je kunt ze
  toevoegen om alleen te lezen. Dit corrigeert 1.0.3, waarin stond dat elk account gekoppeld kan
  worden. Een account dat al gekoppeld is, blijft gewoon werken.

### Opgelost
- **Is een account nooit gekoppeld, dan zegt de melding "Verbind je account met Gmail"** in
  plaats van dat de verbinding verlopen is.

## [1.0.4] — 2026-12-22

### Opgelost
- **De balk "Verbinding met Gmail verlopen" verschijnt niet meer bij accounts die nooit zijn
  gekoppeld,** zoals een privé-Gmail. Is een bestaande koppeling verlopen, dan zie je de balk
  nog wel. Een account dat nog niet gekoppeld is, koppel je in Instellingen.

## [1.0.3] — 2026-12-22

### Gewijzigd
- **Je kunt nu postvakken van elk domein koppelen,** bijvoorbeeld @media.nl, en ze als doel
  kiezen wanneer je mail kopieert. Of kopiëren naar zo'n adres lukt, hangt er ook van af of het
  domein op de server is toegestaan; dat is nog niet overal zo.
- **Ook privéaccounts kun je nu koppelen.** Zolang je dat niet hebt gedaan, zie je bij zo'n
  account de balk om opnieuw te verbinden.

### Opgelost
- **Weiger je op het toestemmingsscherm van Google, dan blijft het account gewoon te lezen.**
  Met Escape sluit je dat scherm.
- **Een gedeeld postvak verdwijnt niet meer als de toegang niet kon worden bevestigd.**
- **Een labelstructuur kopiëren lukt ook als het label er al staat met andere hoofdletters.**
  Het bestaande label wordt dan gebruikt.

## [1.0.3-beta.1795680874] — 2026-11-26

### Opgelost
- **Een labelstructuur kopiëren lukt ook als het label er al staat met andere hoofdletters.**
  Had het andere postvak bijvoorbeeld al `Klanten/Team Medemblik` en sleepte je
  `Klanten/TEAM Medemblik`, dan werd er niets gekopieerd en kreeg je "label bestaat al, maar
  kon niet worden opgezocht". Gmail ziet dat als hetzelfde label, en de app nu ook: het
  bestaande label wordt gebruikt en je krijgt de gewone vraag welke berichten er al staan.

### Let op
- **Dit is een testversie voor de volgende versie na 1.0.2.** Hij bevat alles uit 1.0.2 plus
  deze oplossing.

## [1.0.2] — 2026-11-12

### Opgelost
- **"Alle berichten in deze map selecteren" en dan slepen bewaart echt alles.** Stond je lijst
  op 100 per pagina en koos je in Gmail "Alle 153 berichten in … selecteren", dan bewaarde de
  sleep alleen de 100 die op het scherm stonden. De app vraagt nu aan Gmail welke mail er in de
  hele map, zoekopdracht of weergave zit en bewaart die allemaal. Lukt dat niet, dan zegt de
  strook dat in plaats van stilletjes een deel op te slaan. Eén sleep haalt hooguit 2000
  berichten op; zit er meer in, dan staat dat in het overzicht.

## [1.0.1] — 2026-11-03

### Toegevoegd
- **Snelle acties op een mailmelding: beantwoorden, archiveren, verwijderen en gelezen.** Ga
  met je muis over een melding en je ziet vier knoppen. Beantwoorden opent de mail met het
  antwoordvak al open. De andere drie gebeuren op de achtergrond en je ziet het resultaat meteen
  in Gmail. Ze werken ook op meldingen die Gmail zelf stuurt en op meldingen van een gedeeld
  postvak.
- **Kies zelf hoe lang een melding blijft staan.** Bij accounts waar Blijft staan aan staat, kies
  je in Instellingen → Meldingen of de melding blijft tot je hem wegklikt, of na een aantal
  seconden, minuten of uren verdwijnt.
- **Een melding verdwijnt zodra je die mail in de app opent,** in de lijst, in het leesvenster
  of via zoeken. De andere meldingen blijven staan.

### Gewijzigd
- **Een mailmelding zegt precies van wie hij komt en waar hij binnenkwam.** Bovenaan staat het
  adres en de foto van de afzender, daaronder het onderwerp en de eerste regels van de mail, en
  onderaan het postvak, als "Inbox: jouw@adres.nl".
- **Een agendaherinnering volgt dezelfde "blijf staan"-knop als je mail.**
- **Nieuwere Chrome eronder.**

### Opgelost
- **Klik je op een mailmelding, dan opent de mail waar hij over ging,** niet de eerste mail van
  het gesprek. Hij opent in je leesvenster als je dat gebruikt, en begint bovenaan.
- **"Verbinding met Gmail verlopen" verschijnt niet meer als alleen het internet even weg was,**
  bijvoorbeeld net na de slaapstand. De app vraagt dat alleen nog als Google de koppeling echt
  weigert.
- **Na opnieuw inloggen komt elk gedeeld postvak terug in zijn eigen tabblad en venster.**
- **Een venster dat Gmail opent, blijft niet meer wit op een computer waar het beeld steeds
  uitvalt.** De app zet dan hardwareversnelling uit en vraagt of hij opnieuw mag opstarten.
  Aanzetten kan weer via Instellingen → Geavanceerd.
- **Een account houdt zijn kleur,** ook als het adres met hoofdletters binnenkomt.
- **Een venster dat de app over Gmail heen opent, krijgt zijn inhoud altijd mee.**

## [1.0.1-beta.1793366777] — 2026-10-30

### Nieuw
- **Kies zelf hoe lang een melding blijft staan.** Bij accounts waar Blijft staan aan staat,
  bleef een melding tot je hem wegklikte. Nu kies je in Instellingen → Meldingen of dat zo
  blijft, of dat de melding na een tijd verdwijnt: een aantal seconden, minuten of uren.
- **Een melding verdwijnt zodra je die mail in de app opent.** Open je de mail in de lijst,
  in het leesvenster of via zoeken, dan gaat de melding over die mail weg. De andere meldingen
  blijven staan.

### Let op
- **Dit is een testversie voor de volgende versie na 1.0.0.** Hij bevat alles uit 1.0.0 en de
  vorige testversies, plus deze wijzigingen. Alleen wie de testversies aan heeft staan, krijgt
  hem aangeboden.

## [1.0.1-beta.1793363502] — 2026-10-30

### Opgelost
- **Verwijderen, archiveren en gelezen op een melding zie je meteen in Gmail.** De mail
  verdween pas na een paar seconden uit je lijst, waardoor het leek alsof de knop niets deed.
  Nu ververst de lijst direct na de knop. Staat de knop Vernieuwen niet in beeld, dan
  haalt de app de mail zelf uit je inbox-lijst tot Gmail bijgewerkt is.

### Let op
- **Dit is een testversie voor de volgende versie na 1.0.0.** Hij bevat alles uit 1.0.0 en de
  vorige testversies, plus deze wijziging. Alleen wie de testversies aan heeft staan, krijgt
  hem aangeboden.

## [1.0.1-beta.1793188749] — 2026-10-28

### Nieuw
- **Snelle acties op een mailmelding: beantwoorden, archiveren, verwijderen en gelezen.** Ga
  met je muis over een melding en je ziet vier knoppen. Beantwoorden opent de mail in het
  hoofdvenster met het antwoordvak al open, zodat je meteen kunt typen. Archiveren,
  verwijderen en gelezen gebeuren op de achtergrond, zonder dat er iets opengaat; verwijderen
  zet de mail in de prullenbak. Ga je met de muis over een knop, dan zie je wat hij doet.

### Opgelost
- **De knoppen staan nu ook op meldingen die Gmail zelf stuurt.** Bij de meeste meldingen
  verschenen archiveren en gelezen niet als je met de muis over de melding ging. Nu wel.
- **De knoppen op meldingen van een gedeeld postvak doen het.** Archiveren of gelezen op een
  melding van een postvak waar je gemachtigde van bent, deed niets. Nu wel.

### Let op
- **Dit is een testversie voor de volgende versie na 1.0.0.** Hij bevat alles uit 1.0.0 en de
  vorige testversies, plus deze wijzigingen. Alleen wie de testversies aan heeft staan, krijgt
  hem aangeboden.

## [1.0.1-beta.1792585101] — 2026-10-21

### Opgelost
- **Een mailmelding opent de mail in je leesvenster.** Heb je het leesvenster naast of onder
  de lijst staan, dan opende een klik op een melding de mail toch over de hele breedte van
  het venster, en was je lijst weg. Nu opent de mail zoals wanneer je er zelf op klikt: in
  het leesvenster, met de lijst ernaast. Zonder leesvenster opent hij zoals altijd.

### Let op
- **Dit is een testversie voor de volgende versie na 1.0.0.** Hij bevat alles uit 1.0.0 en de
  vorige testversies, plus deze wijziging. Alleen wie de testversies aan heeft staan, krijgt
  hem aangeboden.

## [1.0.1-beta.1792480638] — 2026-10-20

### Opgelost
- **Klik je op een mailmelding, dan opent de nieuwe mail, niet een oude.** Komen er meer
  mails met hetzelfde onderwerp binnen, zoals antwoorden in een gesprek, dan opende een klik
  vaak de allereerste mail van dat gesprek, soms van lang geleden. Dat gebeurde vooral als
  Gmail elke mail als eigen regel toont in plaats van als gesprek. Nu opent de mail waar de
  melding over ging, en ook de afzender en de eerste regels op de melding horen bij die mail.
- **De geopende mail begint bovenaan.** Na een klik op een melding sprong het scherm naar
  het midden van de mail, bij een lange mail ver de tekst in. Nu staat de kop van de mail
  bovenaan in beeld.

### Let op
- **Dit is een testversie voor de volgende versie na 1.0.0.** Hij bevat alles uit 1.0.0 en de
  vorige testversies, plus deze wijzigingen. Alleen wie de testversies aan heeft staan, krijgt
  hem aangeboden.

## [1.0.1-beta.1792152552] — 2026-10-16

### Gewijzigd
- **Een mailmelding zegt nu precies van wie hij komt en waar hij binnenkwam.** Bovenaan staat
  het e-mailadres van de afzender, daaronder het onderwerp en de eerste regels van de mail.
  Onderaan staat in welk postvak de mail binnenkwam, als "Inbox: jouw@adres.nl". Kan de app
  de mail niet zo snel opzoeken, dan verschijnt de melding zoals voorheen, met de naam van de
  afzender. Staat "onderwerp tonen" uit, dan blijven ook de eerste regels weg.

### Let op
- **Dit is een testversie voor de volgende versie na 1.0.0.** Hij bevat alles uit 1.0.0 en de
  vorige testversies, plus deze wijziging. Alleen wie de testversies aan heeft staan, krijgt
  hem aangeboden.

## [1.0.1-beta.1792143613] — 2026-10-16

### Opgelost
- **Een mailmelding toont wie je mailt, niet jezelf.** Op de kaart stond de foto van je eigen
  account, waardoor het leek alsof je jezelf had gemaild. Nu staat er de foto van de afzender
  als Gmail die meegeeft, en anders de eerste letter van zijn naam. Welk account de mail kreeg,
  zie je aan de gekleurde rand en het adres onderaan. Staat "afzender tonen" uit, dan blijft
  ook de foto weg.
- **"Verbinding met Gmail verlopen" verschijnt niet meer als alleen het internet even weg
  was.** De app vroeg je opnieuw te verbinden zodra het verlengen van de koppeling één keer
  mislukte, ook als dat kwam doordat de laptop net uit de slaapstand kwam en nog geen internet
  had. Nu vraagt hij dat alleen als Google de koppeling echt weigert. Lukt verlengen niet om een
  andere reden, dan probeert hij het na 30 seconden opnieuw. De app verlengt de toegang nu ook
  tien minuten vóórdat die afloopt, en meteen na het ontwaken uit de slaapstand. Elke mislukte
  verlenging staat met de reden in het meldingenlog.
- **Na opnieuw inloggen komt ook het gedeelde postvak terug, in zijn eigen tabblad en
  venster.** Was je uitgelogd, dan kwam na het inloggen alleen je eigen mail terug. Het
  tabblad van een gedeeld postvak bleef op de inlogpagina staan, of toonde je eigen inbox.
  Nu gaat elk tabblad na het inloggen terug naar het postvak waar het voor is, ongeacht in
  welk tabblad je inlogde.

### Let op
- **Dit is een testversie voor de volgende versie na 1.0.0.** Hij bevat alles uit 1.0.0 en de
  vorige testversies, plus deze wijzigingen. Alleen wie de testversies aan heeft staan, krijgt
  hem aangeboden.

## [1.0.1-beta.1791296022] — 2026-10-06

### Opgelost
- **Een venster dat Gmail opent, blijft niet meer wit op een computer waar het beeld steeds
  uitvalt.** Valt de grafische weergave kort na elkaar steeds uit, dan zet de app
  hardwareversnelling uit en vraagt of hij opnieuw mag opstarten. Aanzetten kan weer via
  Instellingen > Geavanceerd.

### Let op
- **Dit is een testversie voor de volgende versie na 1.0.0.** Hij bevat alles uit 1.0.0 en de
  vorige testversie, plus deze wijziging. Alleen wie de testversies aan heeft staan, krijgt hem
  aangeboden.

## [1.0.1-beta.1791288374] — 2026-10-06

### Gewijzigd
- **Een agendaherinnering volgt nu dezelfde "blijf staan"-knop als je mail.** Staat die knop
  voor het account aan, dan blijft de herinnering staan tot je hem wegklikt. Staat hij uit, dan
  verdwijnt hij na een paar seconden, net als een mailmelding.

### Opgelost
- **Een account houdt zijn kleur.** Kwam het adres van een account met hoofdletters binnen, dan
  werd de kleur die je had gekozen niet gevonden.
- **Een venster dat de app over Gmail heen opent, krijgt zijn inhoud altijd mee.** Soms ging die
  inhoud verloren als het venster nog niet klaar was, en bleef het leeg.

### Let op
- **Dit is een testversie voor de volgende versie na 1.0.0.** Hij bevat alles uit 1.0.0, plus
  deze wijzigingen. Alleen wie de testversies aan heeft staan, krijgt hem aangeboden.

## [1.0.0] — 2026-10-06

### Toegevoegd
- **Een postvak in zijn eigen venster.** Sleep een tabblad van de balk af en dat postvak krijgt
  een eigen venster, bijvoorbeeld op je tweede scherm. Terugslepen naar de balk zet het weer
  terug. Via het rechtermuismenu op een tabblad kan het ook.
- **Gedeelde postvakken: zelf kiezen, meldingen, en ze blijven weg als je ze weghaalt.** Je vinkt
  aan welke gedeelde postbussen erbij komen. Ze geven nu ook meldingen bij nieuwe mail. Een
  postvak dat je weghaalt, komt na een herstart of update niet meer terug. Wordt je toegang
  ingetrokken, dan verdwijnt het binnen het uur uit de balk.
- **Mail kopiëren naar andere postvakken is sneller en veiliger.** Meerdere postvakken worden
  naast elkaar gevuld. Ongelezen mail komt ongelezen aan. Bovenaan de labellijst staan de labels
  waar je vandaag al naartoe kopieerde. Mislukt er een mail, dan zie je welke en waarom, met één
  knop om precies die opnieuw te versturen. Een kopie wordt nooit twee keer gedaan.
- **Een rondleiding bij de eerste start.** Laat zien wat de app aan Gmail toevoegt, zoals mail
  naar het venster slepen. Opnieuw te starten bij Instellingen → Algemeen.
- **Een update laat eerst zien wat erin zit,** voordat je hem installeert.
- **De app meldt zelf wat er misgaat.** Een crash gaat met de logboeken automatisch naar de
  ontwikkelaar, zonder dat je iets hoeft te doen.
- **Testversies zijn een keuze.** Alleen wie bij Instellingen → Updates de testversies aanzet,
  krijgt ze.

### Gewijzigd
- **Nieuwere Chrome eronder,** dus Google zegt niet meer dat je browser te oud is.
- **Klik je op een melding, dan opent precies die mail,** niet een oudere mail uit hetzelfde
  gesprek.
- **Een gedeeld postvak toont nooit stilletjes je eigen inbox.** Lukt openen niet, dan staat dat
  er gewoon.
- **De balk blijft leesbaar met veel postvakken,** de sneltoetsen Ctrl+1 tot 9 volgen de
  volgorde van je tabbladen, en alle vensters van de app volgen de donkere modus.
- **De instelling "Google-apps" geldt overal,** hoe je zo'n app ook opent.
- **Afdrukken werkt:** de afdrukpagina opent in je browser met het gewone voorbeeld.

## [1.0.0-beta.1791189638] — 2026-10-05

### Opgelost
- **Afdrukken werkt weer.** De printknop in Gmail deed niets bruikbaars: de afdrukpagina
  verscheen in plaats van je inbox, zonder voorbeeld. Nu opent die pagina in je browser, op
  hetzelfde account, met het gewone afdrukvoorbeeld. Je moet daarvoor in je browser met dat
  account ingelogd zijn.
- **De melding over een nieuwe versie toont gewone tekst.** Wat er in een update nieuw is,
  stond vol met codes als `<p>` en `<strong>`. Je leest het nu zoals het bedoeld is.

### Let op
- **Dit is de nieuwe testversie voor 1.0.0.** Hij bevat alles uit de vorige testversie, plus
  deze twee reparaties.

## [1.0.0-beta.1791184086] — 2026-10-05

### Toegevoegd
- **Mail die niet overkwam, krijgt een naam en een tweede kans.** Ging bij slepen of kopiëren
  één mail mis, dan zei het paneel "1 mislukt" en verder niets: welke mail, waarom en hoe je hem
  er alsnog bij kreeg, moest je zelf uitzoeken. Nu staat in het paneel per mail het onderwerp en
  de reden, met één knop die precies die mails opnieuw verstuurt, naar dezelfde postvakken en
  labels als de eerste keer. Wat al was aangekomen, wordt niet nog een keer verstuurd.
- **Een grote kopieeropdracht biedt aan het eind aan wat er onderweg misging.** Bij een opdracht
  die in delen loopt, worden de verloren mails per deel bijgehouden en pas aan het eind samen
  aangeboden, met een knop onder de slotregel. Heb je het paneel al dichtgedaan, dan komt er een
  melding; klik je die aan, dan opent het paneel op het verslag, met dezelfde knop.

### Opgelost
- **Een gedelegeerd postvak toont niet meer stilletjes je eigen inbox.** Google geeft een
  gedeeld postvak bij elke start een nieuw adres, en een oud adres werkt meestal nog maar soms
  niet meer. Dan liet het tabblad je eigen inbox zien alsof het het gedeelde postvak was, of het
  bleef leeg terwijl het geselecteerd leek. De app opent het postvak nu meteen, ziet binnen een
  paar seconden als er het verkeerde postvak staat, en zet het tabblad dan zelf op het nieuwe
  adres. Lukt dat na een paar pogingen nog steeds niet, dan staat er in het tabblad dat het
  postvak niet geopend kan worden, in plaats van dat je ongemerkt in de verkeerde mail werkt.
- **Een half gelukte sleep kleurt niet meer groen.** Kwam maar een deel van de mail aan, dan zag
  het resultaat er hetzelfde uit als een sleep die helemaal gelukt was.
- **Een gekopieerde sleep wordt nooit nog eens helemaal gekopieerd.** Was een kopie eenmaal
  begonnen, dan kon een tweede klik op Kopieer alles opnieuw versturen — zo kwamen er in augustus
  717 mails dubbel in een postvak. Dat kan niet meer; alleen de mails die echt misgingen kunnen
  nog een keer.

### Gewijzigd
- **Een haperende grafische kaart levert geen foutmelding meer op voor iets wat vanzelf herstelt.**
  Windows start dat onderdeel zelf opnieuw en het venster blijft gewoon tekenen, dus een enkele
  keer wordt nu alleen in het logboek gezet. Pas als het binnen tien minuten drie keer gebeurt,
  gaat er een melding naar de ontwikkelaar.

### Let op
- **Dit is de testversie voor 1.0.0, de eerste definitieve versie.** Gebruik hem een paar dagen
  zoals je de app altijd gebruikt. Zit er niets meer in wat stoort, dan komt dezelfde versie uit
  als 1.0.0, en die krijgt iedereen aangeboden, ook wie de testversies uit heeft staan.

## [1.0.0-beta.1789652279] — 2026-09-17

### Toegevoegd
- **Een postvak kan in zijn eigen venster.** Tien postvakken in één venster is veel venster, en
  twee postvakken naast elkaar op twee schermen kon helemaal niet: de app had precies één
  venster en elk postvak hing eraan. Sleep je een tabblad van de balk af, dan krijgt dat postvak
  een venster voor zichzelf; laat je het op de balk van een ander venster vallen, dan hoort het
  daar. Wat meereist is de pagina zelf, niet een nieuwe: je scrollpositie, het geopende gesprek
  en het half getypte antwoord staan er na de verhuizing nog. De agenda en de Google-apps van
  dat postvak gaan mee, want die zijn samen één tabblad. Sluit je zo'n venster, dan komen de
  postvakken terug in het hoofdvenster — een postvak is geen document, sluiten mag het niet
  weggooien. Wie niet sleept doet hetzelfde via het rechtermuismenu op een tabblad.
- **De balk neemt een tabblad overal aan, en zegt vooraf waar het landt.** Een postvak neerzetten
  betekende een ander tabblad raken: bij twee korte namen een doel van een paar centimeter, met
  de rest van de balk die je sleep opslokte en er een nieuw venster van maakte. De hele balk is
  nu één neerzetgebied en licht op zolang je erboven hangt. Tijdens het slepen zie je een kaartje
  met de kleur en de naam van het postvak en een blauwe plus meelopen — ook buiten het venster,
  waar Windows eerst een "mag niet"-teken stempelde terwijl juist daar het eigen venster ontstaat.
  Tussen tabbladen wijst een streepje de plek waar het tabblad terechtkomt, en de ruimte na het
  laatste tabblad betekent nu "achteraan" in plaats van niets.
- **Een gevonden update laat eerst zien wat erin zit.** Een nieuwe versie was een kaartje met een
  versienummer en verder niets, en "Wat is er nieuw" kon alleen de notities van de versie tonen
  die je al had — lezen waar je aan begint kon dus niet. Die notities bestonden al en werden
  weggegooid; nu opent een gevonden versie ze meteen, in een venster over de app heen. Esc, de
  achtergrond en "Niet nu" sluiten het, en gesloten is een besluit: er komt niet elk kwartier
  opnieuw een herinnering. Downloaden doet precies wat de knop in de instellingen doet.

### Opgelost
- **Een agendaherinnering blijft staan tot je hem wegklikt.** Hij kwam altijd op tijd binnen,
  stond zes seconden rechtsonder en was daarna voorgoed weg: geen getal, geen lijst, niets om hem
  in terug te vinden. Keek je op dat moment in een ander venster, dan zag je hem pas als je later
  de agenda opende — en dan leek het alsof de melding een dag te laat kwam. Google Agenda zegt bij
  elke herinnering zelf dat de kaart moet blijven staan tot iemand hem wegklikt, en die boodschap
  ging onderweg verloren; nu niet meer. Voor mail verandert niets: dat blijft zes seconden, want
  daar staat het bericht nog in je postvak met een getal erbij. De instelling "Melding blijft
  staan" per postvak werkt zoals eerst en kan een kaart nog steeds vasthouden — alleen kan de
  pagina nu ook zelf om vasthouden vragen, en nooit om het tegendeel.

### Gewijzigd
- **Testversies zijn voortaan een keuze, niet iets wat je overhoudt.** Wie op een beta zat kreeg
  de volgende beta om één reden: hij zat op een beta. Die regel komt uit de updater zelf, en een
  instelling die niemand had aangeraakt nam hem over — dus bleef een installatie onafgemaakte
  versies aangeboden krijgen zonder er ooit om te hebben gevraagd. Voor iedereen die de schakelaar
  niet heeft omgezet staat hij nu uit, wat de huidige versie ook is. Dat betekent bewust ook: zit
  je op een beta met de schakelaar uit, dan krijg je niets aangeboden tot er een definitieve versie
  is. Bij Updates staat dat er dan ook zo, en dat is geen storing.

## [1.0.0-beta.1789125695] — 2026-09-11

### Toegevoegd
- **De app meldt zelf wat er misgaat.** Een crash die niemand doorgeeft wordt niet opgelost, en
  bijna niemand geeft er een door: het feedbackvenster vraagt erom dat je het zelf opmerkt,
  beschrijft en verstuurt. Vanaf nu merkt de app het zelf en stuurt hij het bericht met de
  logboeken erbij, vanuit het postvak waar je in zit. Je hoeft niets te doen en je ziet er niets
  van — behalve de storing zelf, op de plek waar hij gebeurde: een postvak dat vastloopt zegt dat
  in dat postvak. Uit de logboeken gaan eerst de gegevens van je mail: afzender, ontvangers,
  onderwerp en berichtnummers blijven thuis, alleen wat er wanneer gebeurde gaat mee. Een crash
  zonder internet of nog vóór het koppelen van een account gaat niet verloren: die wacht en
  vertrekt bij de volgende start. En hij overdrijft niet — dezelfde fout gaat hoogstens eens per
  zes uur de deur uit.
- **Mail die ongelezen was, komt ongelezen aan.** Kopieerde je ongelezen mail naar een ander
  postvak, dan stond die daar als gelezen — precies het enige wat je nog moest weten was weg. De
  leesstatus reist nu mee. Dat kost geen extra werk en geen extra wachttijd: hij stond al in het
  antwoord dat de app toch al ophaalde. Alleen bij een postvak zonder koppeling is die status niet
  te achterhalen; dan komt de mail aan als gelezen, zoals altijd.

### Opgelost
- **Een structuur kan niet meer in zichzelf terechtkomen.** Sleepte je een label mét "Structuur
  overnemen" naar een postvak dat dat label al heeft, dan mocht je dat bestaande label aanwijzen
  als plek — en dan kwam `Klanten` in `Klanten/Klanten` te staan, met alles eronder een niveau
  dieper in een kopie van zichzelf, en je mail erin. Terugdraaien kon alleen met de rollback van
  diezelfde kopie. Die keuze bestaat niet meer: labels die bij de gesleepte structuur horen staan
  niet meer in de lijst. Ook Postvak IN, Met sterren en Belangrijk zijn weg als bestemming zolang
  de structuur aan staat: onder die drie kan geen label hangen — dat is geen instelling van ons
  maar hoe Gmail met namen omgaat. Losse mail in Postvak IN zetten kan gewoon nog.
- **De bovenste keuze zegt nu wat hij doet.** "Bovenin" was precies de plek die je moest kiezen om
  je mail in de mapjes te krijgen die er al stonden, en precies de plek die klonk alsof je alles
  los bovenaan dumpte. Die regel heet nu "Samenvoegen met «Klanten»" als het postvak dat label al
  heeft, of "Nieuw bovenin: «Klanten»" als het er nog niet is, met daaronder in kleine letters wat
  dat betekent. Hij staat bovenaan, los van het kopje "Plaats onder" dat bij de labels eronder
  hoort, en het labeltje onderin het venster zegt precies hetzelfde.
- **De balk met postvakken blijft leesbaar, ook met twintig postvakken.** De tabbladen liepen
  gewoon van het scherm af: niets liet zien dat er meer waren, en opende je een postvak vanuit de
  zijbalk of een melding, dan kon dat tabblad buiten beeld blijven staan. Nu geven eerst de namen
  mee, daarna blijft alleen het rondje met de foto over (het adres blijft in de tooltip), en pas
  als het dan nog niet past schuift de rij — met een knopje ernaast dat zegt hoeveel postvakken je
  niet ziet en ze in een lijstje opent, inclusief hun aantal ongelezen berichten. Het postvak dat
  je opent schuift voortaan altijd vanzelf in beeld.
- **De vensters van de app zelf gaan mee met de donkere modus.** Het kopieervenster, het lijstje
  "gedeeld postvak toevoegen" en het keuzevenster voor de afzender bleven wit terwijl de rest van
  de app donker stond. Die vensters staan los van het hoofdvenster en kregen de themakeuze nooit
  te horen; nu wel, zoals de meldingen dat al deden.

### Let op
- **Je wordt één keer om nieuwe toestemming gevraagd.** Het versturen van een storingsmelding
  vraagt een recht dat de app nooit eerder nodig had, en een bestaande koppeling kan dat er niet
  alsnog bij krijgen. Bij Instellingen → Accounts staat daarom "Nieuwe toestemming nodig" bij je
  accounts; één keer opnieuw koppelen is genoeg. Er is niets mis met de koppeling zelf — de app
  vraagt om meer dan eerst.

## [1.0.0-beta.1788503135] — 2026-09-04

### Opgelost
- **Google zegt niet meer dat je browser te oud is.** De app draaide op de Chrome-versie van
  Electron 31 (Chrome 126), en die is Google inmiddels voorbijgelopen: Spreadsheets en Documenten
  zetten er een balk boven de pagina dat deze browserversie niet meer wordt ondersteund. De app
  draait nu op Electron 44, met Chrome 152 eronder. Verder werkt alles zoals eerst; alleen de
  motor onder de app is nieuwer, en daarmee ook de beveiligingsupdates die Google en Chrome
  sindsdien hebben uitgebracht.
- **De instelling "Google-apps" geldt nu op élke manier waarop zo'n app opengaat.** Bij
  "Google-apps" kun je zeggen dat een app in de browser hoort, in een eigen venster of gewoon in
  de app — maar alleen de knoppen in de balk hielden zich daaraan. Vijf andere routes deden hun
  eigen ding: een bijlage die je via "Openen met → Google Spreadsheets" opende, een link die de
  pagina in hetzelfde venster volgde in plaats van er een nieuw te openen, een melding uit Agenda
  of Chat, een link in een los venster (opstelvenster, pop-out, of een app die al in een eigen
  venster stond), en elk venster dat Gmail zelf opende — dat laatste had zelfs helemaal geen
  regels, ook geen linkwaarschuwing. Alle vijf gaan nu door dezelfde beslissing. Zet je een app
  op "in de browser", dan komt hij daar terecht, hoe je hem ook tegenkomt.
- **Maar zit je al ín een app, dan blijf je daar.** Eén uitzondering op het bovenstaande, en de
  belangrijkste: staat Spreadsheets op "in de browser" en klik je binnen een spreadsheet door naar
  een ander tabblad of een andere sheet, dan blijft dat waar je bent. "In de browser openen" gaat
  over hoe je een app bereikt, niet over eruit gegooid worden zodra je er bent. Voor mail geldt
  hetzelfde als altijd: een pop-out, een los bericht of een opstelvenster blijft in de app, wat er
  bij Google-apps ook staat ingesteld.
- **Je eigen postvak bleef staan in "Label leegmaken", ook na het slepen van mail.** Het lijstje
  postvakken kwam uit hetzelfde antwoord als het kopieervenster, en dat venster laat met opzet één
  postvak weg: het postvak waar je net mail uit hebt gesleept, want daarheen kopiëren heeft geen
  zin. Voor leegmaken bestaat die bron niet, dus verdween je eigen postvak uit de keuzelijst zodra
  je die dag één keer mail uit Gmail had gesleept — tot de eerstvolgende herstart, die het
  onthouden bronpostvak wist. Het lijstje in de instellingen vraagt nu om álle postvakken; het
  kopieervenster laat de bron weg zoals eerst.
- **Ctrl+1 tot 9 werken zonder eerst in de pagina te klikken.** De sneltoetsen komen binnen bij het
  venster-onderdeel dat op dat moment de toetsen heeft, en er waren drie momenten waarop dat
  niemand was: een venster waar je nog niet in had geklikt, een postvakwissel — want die maakte het
  oude postvak onzichtbaar terwijl de toetsen dáár nog lagen — en het instellingenpaneel, dat elk
  postvak wegzet. In alle drie kwam Ctrl+1 tot 9 (en Ctrl+N, en de zoomtoetsen) bij niets uit, tot
  je ergens in de pagina klikte. De toetsen verhuizen nu mee met wat je op het scherm ziet: naar
  het postvak dat naar voren komt, naar de app zelf als het paneel de postvakken wegzet, en terug
  naar het postvak als het paneel weer dichtgaat. Hetzelfde geldt voor het lijstje "gedeeld
  postvak toevoegen", dat de toetsen ook niet meer meeneemt als het sluit. Staat het venster op de
  achtergrond, dan blijft de app van je toetsen af: hij pakt ze pas als je zelf terugkomt.

## [1.0.0-beta.1788351630] — 2026-09-02

### Toegevoegd
- **Je kiest zelf welke gedeelde postbussen erbij komen.** "Gedelegeerd postvak toevoegen" haalde
  in één klap alles binnen waar je gemachtigd voor bent — vijf postbussen erbij terwijl je er één
  wilde, en de enige manier terug was ze stuk voor stuk weer weghalen. De knop opent nu een lijstje
  met aanvinkvakjes: alleen wat je aanvinkt komt in de balk. Staat er niets in de lijst, dan zegt
  het venstertje ook waarom — alles staat er al, of het navragen lukte niet.
- **De app controleert elk uur bij Google of je gedeelde postbussen nog van jou zijn.** Een
  machtiging die tijdens je werkdag wordt ingetrokken hoefde tot nu toe op een herstart te wachten;
  nu verdwijnt zo'n postbus binnen het uur uit de balk. Die controle voegt zelf nooit iets toe:
  een postbus komt alleen in de balk doordat jij hem aanvinkt.

- **Een feedbackmail neemt de laatste regels van álle logboeken mee, niet meer twintig van één.**
  Er ging alleen het staartje van het updatelogboek mee, en juist het logboek waar de app zelf in
  bijhoudt wat hij deed — elk gesleept label, elke kopie, elke melding — bleef achter. Precies dat
  is bij bijna elke melding het spoor dat nodig is. Nu gaat van beide zoveel mee als er in een mail
  past, het laatste eerst, en het staat in de mail zelf: geen bijlage, geen bestand, niets om te
  zoeken.

  **Wachtwoorden en de inhoud van je mail gaan er niet in.** Toegangs- en vernieuwingstokens,
  clientgeheimen, inlogcodes, de onderwerpregels die in een melding stonden en de namen boven een
  meldingskaartje worden onleesbaar gemaakt vóórdat er iets de deur uit gaat — ze staan als
  `[redacted]` of `[hidden]` in de mail. Wat blijft staan is waar een fout aan te zien is: welk
  postvak, welk label, hoeveel, hoe lang, en wat er misging.

- **Een macOS-installatie kan zichzelf bijwerken.** De mac-build leverde alleen het schijfimage
  op waar een mens de app uit sleept; het bestand waar de bijwerkcontrole naar kijkt zat er niet
  bij, dus liep die op elke ronde stuk. Dat bestand staat er nu naast.

### Opgelost
- **Een gedeeld postvak toevoegen klapt niet meer je eigen accountmenu open.** De webadressen van
  gedeelde postbussen staan nergens anders dan in het accountmenu van Gmail zelf — er is geen API
  die ze geeft en het adres alleen is niet genoeg — dus moest de app dat menu openen om te kijken.
  Dat gebeurde in de Gmail die jij op dat moment aan het lezen was: je zag je eigen menu open- en
  seconden later weer dichtklappen, alsof de app je muis overnam. Nu wordt Gmail daarvoor los
  ingeladen in een venster dat nooit in beeld komt. Op je scherm beweegt niets meer, en aan het
  resultaat verandert niets.
- **Een lang bericht in het feedbackvenster kon een Google-foutpagina opleveren in plaats van een
  mail.** De mail reist als adres naar Gmail, en Google weigert een adres boven de acht kilobyte.
  Vier duizend getypte tekens werden er in dat adres al meer dan achtduizend, en dan opende er
  geen mailvenster maar een foutmelding — met je hele bericht weg. Er wordt nu gerekend met de
  lengte die het adres echt heeft, en jouw tekst gaat vóór het logboek: als er iets moet wijken,
  wijkt het staartje dat toch al in de bijlage zit.
- **Een groot label naar het venster slepen leek eindeloos te blijven zoeken.** De balk zei
  minutenlang "Mail zoeken…" en Annuleren deed niets, en dat kwam niet door het ophalen: het
  opsommen van het label was toen nog niet eens klaar. Dat opsommen vroeg Google om honderd
  gesprekken per keer waar vijfhonderd hetzelfde kost, dus een label van twintigduizend was
  tweehonderd keer wachten op elkaar, en tussendoor werd niet gekeken of je al op Annuleren had
  gedrukt. Nu gaat het in vijf keer minder stappen, staat er tijdens het zoeken hoeveel
  gesprekken er tot nu toe gevonden zijn, en stopt Annuleren de zoektocht meteen in plaats van
  pas als hij zichzelf uitgelopen heeft.
- **Een gedeelde postbus waar je geen toegang meer toe hebt bleef in de balk staan.** De app
  vroeg bij het opstarten wél welke postbussen van jou zijn, maar mocht er pas eentje weghalen
  als élk van je eigen accounts die vraag had beantwoord — en een account dat niet aan de
  koppeling hangt beantwoordt hem nooit. Daarmee kwam die drempel bij vrijwel iedereen nooit in
  zicht en bleef een ingetrokken machtiging voorgoed als tabje staan, met een view die je eigen
  postvak liet zien. Nu wordt zo'n postbus er apart nog eens naar gevraagd, en op het antwoord
  "jij bent geen gemachtigde van dit postvak" verdwijnt hij bij het opstarten uit de balk. Bij
  een storing, een netwerkfout of een account dat niets kan zeggen blijft hij gewoon staan:
  weghalen gebeurt alleen op een antwoord, nooit op stilte.
- **"Pre-releaseversies ontvangen" weer uitzetten leverde een rode foutmelding op.** Zonder
  betaversies kijkt de app naar de laatste definitieve versie, en die is er nog niet: GitHub
  antwoordt dan met een fout, en die stond voluit in de Updates-instellingen — een adres en
  "HttpError: 406" over een versie die nooit is uitgebracht. Er is niets stuk en er valt niets
  opnieuw te proberen, dus staat er nu wat er echt aan de hand is: er is nog geen definitieve
  versie, dus je blijft op de versie die je hebt. Een echte storing — een mislukte download,
  een bestand dat niet klopt — blijft wél een foutmelding, en de volledige tekst gaat nog
  altijd naar het updatelogboek.
- **De maildrop-lijst is niet langer alleen Nederlands.** Het venster dat opengaat als je mail
  uit Gmail sleept had zijn teksten in de code staan, dus stond het in het Nederlands terwijl de
  rest van de app Engels was. Het leest nu dezelfde taalinstelling als de instellingen en de
  meldingen, in alle drie de schrijfwijzen. Hetzelfde gold voor drie regels in "Labels opruimen",
  waaronder de knop die mail naar de prullenbak verplaatst.
- **Instellingen sluiten via "Accounts opnieuw zoeken", de plusknop of een gedeeld postvak
  toevoegen liet een leeg venster achter.** Vier van de vijf manieren om het paneel te sluiten
  vertelden dat niet aan de app zelf, dus bleven de Gmail-views verborgen: je zag de balk boven
  een lege ruimte tot er iets anders een view opende. Ook de rondleiding kwam daardoor op een
  verborgen Gmail uit.
- **Een kopieeropdracht die zijn rollback-journaal niet kon wegschrijven liep vast en liet
  labels achter.** Van alle schrijfacties was dit de enige zonder opvang, en juist deze legt vast
  wat er teruggedraaid moet worden. Ging hij mis — een netwerkschijf die even weg is — dan dacht
  de app de rest van de sessie dat er nog een kopie liep, deed pauze en stop niets, en bleven er
  onzichtbare hulplabels in je postvakken staan die nooit meer opgeruimd werden. Nu wordt de
  kopie geweigerd vóórdat er iets verstuurd is, worden de hulplabels meteen weer weggehaald, en
  zegt het venster waarom.
- **Een mailtje kon ongemerkt verdwijnen als Google er even niet bij kon.** Bij het ophalen van
  nieuwe mail werd de leeswijzer ook doorgeschoven als één bericht niet gelezen kon worden — dat
  bericht kwam daarna nooit meer langs, dus voor een gedeeld postvak kwam er ook geen melding
  van. De leeswijzer blijft nu staan tot de hele ronde gelukt is.
- **Ctrl+1 tot 9 sprong naar het verkeerde account.** De sneltoetsen volgden de volgorde waarin
  de app je accounts had gevonden, niet de volgorde van je tabjes; had je een tabje versleept,
  dan kwam je bij een ander postvak uit dan je aanwees. Ze volgen nu de balk.
- **Een account toevoegen zonder internet liet een blanco vlak over het venster achter.** Het
  toestemmingsscherm van Google wachtte op een antwoord dat bij een mislukte verbinding nooit
  komt, en dat vlak ging alleen weg door de app af te sluiten. Nu stopt het met een melding.
- **Een gedeeld postvak werd overgeslagen als jouw eigen eerste account net was verlopen.** De
  app vraagt bij Google namens elk van je accounts, maar stopte al na het eerste dat "nee" zei —
  ook als dat "nee" niets met het postvak te maken had. Alle accounts worden nu langsgegaan.
- **Een account verwijderen kon halverwege blijven steken.** Sloeg de app tussendoor iets niet op
  — volle of geblokkeerde schijf — dan bleef het account gewoon in de balk staan, zonder melding.
  Zo'n mislukte opslag stopt de rest van de opruiming niet meer.
- **Downloadmeldingen negeerden "niet storen" en stille uren, geluid inclusief.** Een download
  die klaar was terwijl je meldingen uit had, verscheen alsnog met een geluidje. Nu geldt voor
  downloads dezelfde regel als voor mail.
- **Slepen naar het bureaublad werkte niet op een postvak dat langzaam opstartte.** De pagina
  vroeg vijftien keer of het mocht en gaf het daarna op; een account dat pas later klaar was,
  kreeg de sleepstrook nooit. De app geeft nu zelf antwoord zodra het account bekend is.
- **Sneller en zuiniger op de achtergrond.** Je voorkeuren werden bij elk gebruik opnieuw van
  schijf gelezen en nagekeken — bij een melding of een badge-update tientallen keren per minuut;
  ze staan nu één keer in het geheugen. De rapportagetimers liepen in elk Google-tabblad terwijl
  alleen Gmail ze gebruikt, en de zoekopdracht achter je ongelezenteller werd honderd keer te
  duur ingeboekt, waardoor een kopieeropdracht er een halve seconde op wachtte.
- **Ongeveer achthonderd regels code eruit.** De relay-push die al uitgeschakeld was, de
  "venster opnieuw opbouwen"-paden die nooit konden lopen, dubbele lijsten en meetellers, en de
  tests die alleen die dode code nog aanraakten. Voor jou verandert er niets; voor ons betekent
  het dat wat er staat ook echt gebruikt wordt.

## [1.0.0-beta.1788180489] — 2026-08-31

### Opgelost
- **De rondleiding startte niet vanzelf na het inloggen.** Op een verse installatie druk je
  niet op de plus: de Gmail-view staat al open op een inlogpagina, je logt daar in, en de app
  vindt dat account zelf. De rondleiding stond te wachten op die plusknop en kwam dus nooit.
  Hij kijkt nu of deze installatie ooit een postbus heeft gehad, en begint bij de eerste die
  binnenkomt — hoe je die ook toevoegt.

## [1.0.0-beta.1788179222] — 2026-08-31

### Toegevoegd
- **Een rondleiding die je bij de eerste postbus door de app loopt.** Alles wat deze app aan
  Gmail toevoegt is onzichtbaar tot iemand het je vertelt: dat de strook bovenin één tab per
  postbus is, dat de rechtermuisknop op een tab de agenda en Drive opent, en vooral dat je mail
  naar het venster kunt slepen. Voor dat laatste is geen knop, want het gebaar *is* de knop. In
  negen stappen komt het één keer langs, op het moment dat je je eerste postbus toevoegt.

  Elke stap laat zien waar hij over gaat in plaats van het te beschrijven. Heb je nog maar één
  postbus, dan leent de balk er een voorbeeldtabje bij, zodat wisselen en herschikken iets
  hebben om aan te wijzen. De stap over de rechtermuisknop opent het échte menu, onder je eigen
  tab. De balk waar je mail op laat vallen en de labelkiezer worden getoond zoals ze eruitzien,
  niet nagemaakt. En staat er geen Google-app vastgezet, dan komt daar ook een voorbeeld voor.

- **De rondleiding is opnieuw te starten bij Instellingen, Algemeen.** Hij komt één keer
  vanzelf en daarna nooit meer, en dat werkt alleen als overslaan zonder risico is. Wie hem
  wegklikt en er later toch langs wil, hoeft niets opnieuw in te stellen.

## [1.0.0-beta.1787920120] — 2026-08-28

### Toegevoegd
- **Boven de labels van elk postvak staan de labels waar je vandaag al naartoe kopieerde.**
  Een postvak heeft honderden labels en een dag werk gaat meestal naar twee of drie ervan, dus
  begon elke sleep met hetzelfde woord intypen. Onder het kopje **Recent** staan nu de vijf
  labels waar die dag een kopie in is beland, de laatste bovenaan, per postvak apart. De lijst
  gaat over vandaag: morgen begint hij leeg en vult hij zich vanzelf weer. Zodra je iets in
  het zoekveld typt verdwijnt het kopje, want dan zijn de zoekresultaten de lijst. Een label
  dat bij Google is weggegooid valt er stil uit.

### Opgelost
- **De zoekbalk in de labelkiezer heeft eindelijk echt de cursor.** Het paneel is een eigen
  venster boven Gmail, en zo'n venster krijgt het toetsenbord niet door alleen zichtbaar te
  worden. De cursor stond dus keurig in het zoekveld terwijl wat je typte naar Gmail
  erachter ging. Nu pakt het paneel het toetsenbord zodra het opengaat — ook bij de eerste
  sleep na het opstarten, waar het venster nog gebouwd moest worden. De balk die meldt dat
  een account opnieuw gekoppeld moet worden doet dat uitdrukkelijk niet: die verschijnt
  terwijl je aan het typen bent en hoort je niet te onderbreken.

### Added
- **The labels you already copied into today sit above each mailbox's list.** A mailbox holds
  hundreds of labels and a day's work usually goes into two or three of them, so every drag
  started by typing the same word again. Under a **Recent** heading you now get the five
  labels a copy landed in that day, the most recent first, per mailbox. The list is about
  today: tomorrow it starts empty and fills itself again. The moment you type in the search
  box the heading goes, because then the search results are the list. A label deleted at
  Google quietly drops out of it.

### Fixed
- **The search box in the label picker finally really has the caret.** The panel is a window
  of its own above Gmail, and such a window does not get the keyboard merely by becoming
  visible. The caret sat neatly in the search box while what you typed went to Gmail behind
  it. The panel now takes the keyboard the moment it opens — including on the first drag
  after a start, where the window still had to be built. The bar telling you an account needs
  reconnecting explicitly does not: it appears while you are typing and has no business
  interrupting you.

## [1.0.0-beta.1787916585] — 2026-08-28

### Toegevoegd
- **Een postvak dat je weghaalt blijft weg, ook na een update.** Verwijderen hield maar één
  sessie stand. Bij de volgende start zoekt de app opnieuw welke Google-accounts op deze
  computer zijn ingelogd, en vraagt hij Google opnieuw welke postvakken aan je gedelegeerd
  zijn — en alles wat hij vond kwam terug. Wie twintig delegaties heeft, klikte na elke
  update twintig rijen opnieuw weg. De app onthoudt nu wat je hebt weggehaald. Onder de
  accountlijst in de instellingen staat **Verborgen postvakken**, met per adres een knop om
  het terug te zetten: een gedelegeerd postvak staat er binnen een minuut weer, een eigen
  account bij de volgende start. Wordt een delegatie bij Google later echt ingetrokken, dan
  vergeet de app hem ook uit dat lijstje, zodat hij gewoon weer verschijnt als je hem
  opnieuw krijgt.
- **Je krijgt nu meldingen van gedelegeerde postvakken.** Die kwamen er nooit, en niet
  doordat er een schakelaar uit stond: Gmail zelf geeft geen bureaubladmelding in het
  venster van een postvak waar je gedelegeerde van bent. Dat is in de log van de app zwart
  op wit terug te zien — wekenlang wél mail die binnenkwam, nooit een melding die Gmail
  opwierp. De app kijkt nu zelf, elke minuut, rechtstreeks bij Google, en laat dezelfde
  kaart zien als bij je eigen accounts: afzender, onderwerp, de kleur van dat postvak.
  Klikken opent die mail in dat postvak, en brengt het postvak in beeld. Mail die er al lag
  toen de app startte blijft stil, dus een postvak met dertig ongelezen berichten geeft geen
  dertig meldingen, en Promoties en Sociaal zwijgen net als bij je eigen accounts. De
  schakelaar per account blijft de baas: staat een postvak op stil, dan blijft het stil.

### Added
- **A mailbox you remove now stays removed, updates included.** Removing one lasted a single
  session. At the next start the app looks again for the Google accounts signed in on this
  machine, and asks Google again which mailboxes are delegated to you — and everything it
  found came straight back. Anyone holding twenty delegations cleared the same twenty rows
  after every update. The app now remembers what you took away. Under the account list in
  settings there is a **Hidden mailboxes** block with a button per address to put one back:
  a delegated mailbox returns within a minute, an own account at the next start. If a
  delegation is later genuinely revoked at Google, the app forgets it from that list too, so
  it simply reappears if you are granted it again.

- **Delegated mailboxes now raise notifications.** They never did, and not because a switch
  was off: Gmail itself raises no desktop notification in the view of a mailbox you are a
  delegate of. The app's own log shows it in black and white — weeks of mail arriving in
  those mailboxes, and never one notification raised by Gmail. The app now looks for itself,
  once a minute, straight at Google, and shows the same card as for your own accounts:
  sender, subject, that mailbox's colour. Clicking opens that mail in that mailbox and
  brings the mailbox to the front. Mail that was already there when the app started stays
  quiet, so a mailbox holding thirty unread does not raise thirty cards, and Promotions and
  Social stay silent exactly as they do for your own accounts. The per-account switch stays
  in charge: a mailbox set to silent stays silent.

## [1.0.0-beta.1787838693] — 2026-08-27

### Opgelost
- **Klikken op een melding opent nu de mail waar de melding over ging, en niet een oudere
  mail in hetzelfde gesprek.** De app stuurde Gmail naar het gesprek en liet aan Gmail over
  welk bericht daarin openklapt. Dat pakt langs twee wegen verkeerd uit: het nummer waarmee
  een gesprek geopend wordt is het nummer van het **eerste** bericht erin, en waar Gmail zelf
  kiest, kiest het het oudste ongelezen bericht — liggen er drie ongelezen antwoorden, dan is
  dat niet degene waarvoor je gewaarschuwd bent. Welke mail het wél was, wist de app allang.
  Die wordt nu aangewezen: opengeklapt en in beeld gescrold, in het venster zelf, in Gmail's
  eigen uitklapvenster en in een los mailvenster, en ook in een gedelegeerd postvak, dat tot
  nu toe altijd de omweg langs de lijst nam. Wordt de mail niet gevonden, dan blijft het
  gesprek openstaan zoals het eerst deed — er gaat niets verloren, er klapt niets dicht.

### Fixed
- **Clicking a notification now opens the mail it was about, not an older mail in the same
  conversation.** The app sent Gmail to the conversation and left it to Gmail which message
  inside it unfolds. That lands wrong along two roads: the id a conversation is opened by is
  the id of its **first** message, and where Gmail chooses for itself it unfolds the oldest
  unread one — with three unread replies waiting, that is not the mail you were told about.
  Which mail it was, the app already knew. It now points at that one: unfolded and scrolled
  to, in the window itself, in Gmail's own pop-out and in a separate mail window, and in a
  delegated mailbox too, which until now always took the detour past the list. When the mail
  cannot be found the conversation is left open exactly as it was before — nothing is lost
  and nothing folds shut.

## [0.3.1-beta.13] — 2026-08-20

### Gewijzigd
- **Gesleepte mail komt op deze computer te staan, niet meer op de server.** De standaardmap
  was de map Documenten, en die is op een domeinprofiel omgeleid naar
  `\\ABOVOMEDIA.local\Files\Redirection\...`. Daardoor ging elke bewaarde mail meteen weer het
  netwerk op, en de share verloor bovendien hele regels uit `log.jsonl` terwijl het bestand
  wel groeide: gemeten 65 KB nullen in een bestand van 578 KB, met complete records ertussen
  weg. De map is nu `%LOCALAPPDATA%\Gmail Desktop\Mail` op Windows en
  `~/Library/Application Support/Gmail Desktop/Mail` op de Mac, waar iCloud niet bij komt.
  **Wat er al bewaard is blijft staan waar het staat** — er wordt niets verplaatst of
  weggegooid, en wie zelf een map had gekozen houdt die. Kiest iemand een map op een share of
  in een syncmap, dan zegt de instelling dat er nu bij.
- **Er wordt één sleep tegelijk opgehaald, en je ziet hoe ver hij is.** De strook boven Gmail
  telt de gesprekken terwijl ze binnenkomen (`12 van 40 opgehaald`) in plaats van alleen
  "bezig met opslaan". Zolang dat loopt ligt er een sluier over Gmail — in elk gekoppeld
  postvak, niet alleen in het postvak waaruit gesleept is — en een tweede sleep wordt
  geweigerd met een melding.
- **Kopiëren naar meerdere postvakken gaat naast elkaar in plaats van na elkaar.** De limiet
  die een kopie afknijpt is die van Gmail zelf en die geldt per postvak, dus drie postvakken
  naast elkaar hebben drie keer die ruimte. De voortgangsbalk noemt daarom geen postvak meer:
  er lopen er meerdere, en één noemen zou niet waar zijn.

### Opgelost
- **Een tweede sleep tijdens het ophalen gooide de eerste weg.** Het ophalen begint met het
  leegmaken van de lijst opgeslagen mail en het opschuiven van de sleepteller, nog voordat er
  één bestand geschreven is. Kwam er in dat gaatje een nieuwe sleep binnen — makkelijk, want
  er was niets dat het tegenhield en van postvak wisselen mocht ook — dan won die, en het
  resultaat van de eerste sleep was er niet meer. Nu houdt één sleep het slot vast tot hij
  klaar is; laat hij het na vijf minuten niet los, dan neemt de volgende het over, zodat een
  verzoek dat nooit antwoordt het slepen niet blokkeert.
- **Een sleep vraagt hetzelfde gesprek niet meer één keer per regel op.** Tien regels uit één
  gesprek waren tien keer datzelfde gesprek ophalen en tien keer helemaal uitlezen. Een
  gemeten sleep vroeg Gmail 742 keer iets waar 79 antwoorden genoeg waren.
- **De dubbelencheck kijkt naar de hele sleep in plaats van naar de eerste tien mailtjes.**
  Dat plafond van tien zat er omdat elke vraag een eigen verzoek was; ze gaan nu gebundeld
  naar Gmail, en wat de app zelf ergens heeft neergezet weet hij daarna zonder te vragen.

### Changed
- **Dragged mail is kept on this machine instead of on the server.** The default folder was
  Documents, which a domain profile redirects to a share, so saved mail went straight back
  onto the network — and that share silently lost whole records from `log.jsonl` while the
  file kept growing. It is now `%LOCALAPPDATA%\Gmail Desktop\Mail` on Windows and
  `~/Library/Application Support/Gmail Desktop/Mail` on a Mac, which iCloud does not sync.
  **Nothing already saved is moved or deleted**, and a folder you picked yourself is kept. A
  folder on a share or in a sync folder now says so in settings.
- **One drag is pulled at a time, and you can see how far it is.** The strip above Gmail
  counts the conversations as they arrive (`12 van 40 opgehaald`) rather than saying only that
  it is busy. While it runs Gmail sits under a veil — in every linked mailbox, not only the
  one dragged from — and a second drag is refused with a message.
- **Copying into several mailboxes runs them side by side.** The limit that binds a copy is
  Gmail's own and it counts per mailbox, so three mailboxes at once have three times that
  room. The progress bar no longer names a mailbox, because more than one is running.

### Fixed
- **A second drag during a pull threw the first one away.** A pull empties the list of saved
  mail and moves the drag counter on before it has written a single file, so a drop landing in
  that gap won and the first drag's results were gone. One pull now holds a lock until it is
  done, and a hold that outlasts five minutes may be taken over, so a request that never
  answers cannot take dragging out of the app.
- **A drag no longer asks Gmail for the same conversation once per row.** Ten rows from one
  conversation were ten fetches and ten full parses of the same thread: 742 requests where 79
  answers were enough.
- **The duplicate check covers the whole drag instead of its first ten mails.** That cap
  existed because every question was its own request; they are batched now, and what the app
  itself filed somewhere it remembers without asking.

### Voor ontwikkelaars
- **Nieuw: `electron/gmail/quota.ts`, `electron/gmail/batch.ts`, `electron/mail/message-index.ts`,
  `electron/mail/drop-lock.ts`, `electron/mail/mail-folder.ts`.** De concurrency-constanten waren
  gokwerk met een opmerking over quota-eenheden ernaast; `quota.ts` rekent nu met Google's eigen
  prijslijst en verdeelt de momenten gelijkmatig, in de volgorde waarin ze gevraagd zijn. Een
  venster dat een hele seconde in één keer uitdeelt levert precies de 429 op waarvan de backoff
  meer kost dan de gelijktijdigheid oplevert — gemeten: 2,2x langzamer bij 32 tegelijk.
- **Batchen levert round trips op en geen eenheden.** Een batch van n telt als n verzoeken voor
  de quota, dus het scheelt wachttijd en geen budget; dat was ook de bedoeling, want de gemeten
  sleep gebruikte een derde van zijn toegestane quota. `messages.insert` kan er niet in: media
  uploads worden in een batch geweigerd. Valt een multipart-antwoord verkeerd uit, dan gaat de
  aanroep terug over het oude pad, met `batch mislukt` of `batch gaf niets bruikbaars` in het log.
- **Uploadruimte wordt in bytes uitgedeeld, niet in mailtjes.** Een vast aantal moest laag genoeg
  zijn voor die ene mail van 11,4 MB en kneep daarmee de negenennegentig van 53 KB af — gemeten
  28% van wat Gmail toestond, puur door die instelling. `COPY_BYTES_IN_FLIGHT` is 64 MB, met een
  plafond op het aantal, en de piek in geheugengebruik wordt daarmee begrensd door het budget in
  plaats van door acht keer de grootste mail.
- **Het slot draagt een token.** Een sleep die antwoordt nadat zijn eigen slot verlopen is mag
  niet het slot vrijgeven van de sleep die hem opvolgde. `DROP_LOCK_MS` is vijf minuten; de
  sluier gaat daarna zelf weg met `Ophalen duurde te lang` in de strook.
- **Nog niet tegen een echte mailbox gedraaid.** De hele keten hierboven — het pacen, het
  batchen, het parallel kopiëren, het slot, de nieuwe map — is met tests gebouwd en niet met een
  postvak. 1627 tests groen, `tsc --noEmit` schoon op beide projecten. Daarom een beta, en de
  eerste draai is er een om het log bij te houden: `batch mislukt`, `batch gaf niets bruikbaars`,
  `[quota] Gmail weigerde binnen het budget` en `tweede sleep geweigerd` zijn alle vier signalen
  dat een van deze stukken niet doet wat de tests zeggen.

## [0.3.1-beta.12] — 2026-08-18

### Opgelost
- **Een submap levert de mail van de submap, niet die van de map erboven.** Een submap is in
  Gmail geen aparte map maar één labelnaam met een schuine streep erin — `Werk/Grote
  klanten` — en Gmail schrijft die naam voluit in de link van de rij. De app las alleen het
  stuk vóór de eerste streep, want een streep op diezelfde plek kondigt ook Gmail's
  paginanummer aan (`/p3`), en hield `Werk/Grote klanten` dus voor `Werk`. Daarna klopte de
  hele keten: dat label werd opgezocht, gaf het id van de hoofdmap, en er kwam alle mail uit
  de hoofdmap mee — een sleep van een submap met vier gesprekken schreef de honderd van de
  map erboven weg. Alleen een afsluitende `/p<nummer>` gaat er nu nog af.
- **En de map waarin die mail landt draagt de naam van de submap.** Een mapnaam kan geen pad
  bevatten, dus de streep werd weggepoetst en de twee namen plakten aan elkaar tot
  `..._label_WerkGrote klanten`. Dat pad was onbereikbaar zolang elke submap als zijn
  hoofdmap binnenkwam; het heet nu `..._label_Werk - Grote klanten`.

### Fixed
- **A subfolder yields the subfolder's mail, not that of the folder above it.** A subfolder is
  not a folder of its own in Gmail but one label name with a slash in it — `Werk/Grote
  klanten` — and Gmail writes that name out in full in the href of the row. The app read only
  what came before the first slash, because a slash in that same place also announces Gmail's
  page number (`/p3`), and so took `Werk/Grote klanten` for `Werk`. Everything after that was
  consistent: that label was looked up, answered with the parent's id, and the whole parent
  folder came along — a drag of a subfolder holding four conversations saved the hundred of
  the folder above it. Only a trailing `/p<number>` comes off now.
- **And the folder that mail lands in is named after the subfolder.** A folder name cannot
  hold a path, so the slash was stripped and the two names glued into
  `..._label_WerkGrote klanten`. That path was unreachable while every subfolder arrived as
  its parent; it now reads `..._label_Werk - Grote klanten`.

### Voor ontwikkelaars
- **De bug zat in één teken van een reguliere expressie.** `labelFromHref` matchte op
  `/#label\/([^/?#]+)/`, waarin de schuine streep het einde van de naam markeert; dat is nu
  `/#label\/([^?#]+)/` met een aparte `/p\d+$` eraf. Beide spellingen die Gmail kan
  aanleveren komen zo op dezelfde naam uit: een echte streep en `%2F`, want
  `decodeURIComponent` maakt van de tweede de eerste. De keten eronder had niets nodig:
  `fetchLabelId` matcht exact op de volledige naam die de API zelf teruggeeft.
- **Twee tests faalden eerst op de oude code.** `labelFromHref` antwoordde `Werk` op
  `#label/Werk/Grote+klanten`, en `writeLabel` schreef de aan elkaar geplakte mapnaam die de
  oude test nog als juist vastlegde. 1419 tests groen, `tsc --noEmit` schoon.
- **Nog niet in een draaiende installatie gezien: een sleep van een hoofdmap met uitgeklapte
  submappen.** `labelFromDragTarget` weigert te gokken zodra het binnen één rij twee
  verschillende labelnamen vindt. Vóór deze fix waren dat er altijd één — de submap werd
  immers gelezen als zijn hoofdmap — en nu zijn ze verschillend. Tekent Gmail de submaprijen
  binnen de rij van de hoofdmap, dan doet een sleep die náást de naam van de hoofdmap begint
  niets meer; op de naam zelf blijft werken, en er komt in geen geval verkeerde mail uit.
  Daarom een beta.
## [0.3.1-beta.11] — 2026-08-18

### Gewijzigd
- **De labelkiezer laat één postvak tegelijk zien.** Elk gekoppeld postvak kreeg een eigen
  kolom in een paneel van 768 px breed, dus bij tien accounts stonden er negen kolommen van
  63 px naast elkaar. Een regel heeft 59 px nodig aan vinkje, icoon en tussenruimte voordat
  de naam begint, dus daar bleef 4 px labelnaam van over, met kolomkoppen afgekapt op zeven
  tekens en één lijst die zo lang werd als het langste postvak. Nu staat er een lijst
  postvakken van 240 px naast één labellijst over de volle breedte, elk met eigen scroll, en
  blijft het adres van het open postvak boven zijn labels staan in plaats van weg te
  scrollen. Per postvak staat in die lijst wat je anders alleen kon zien door erin te kijken:
  een amber stip als deze mail daar al staat, een blauw getal met hoeveel labels je er koos,
  een rode stip als het postvak niet te lezen is, en tijdens zoeken hoeveel labels er
  overblijven — typ "fact" en je ziet meteen in welke postvakken dat iets oplevert. Onderin
  staat per postvak welk label je koos, want met deze indeling is er altijd een postvak uit
  het zicht.

### Opgelost
- **Twee gesleepte mails zijn geen drie meer.** Gmail's eigen "alles selecteren" in de
  werkbalk is dezelfde soort checkbox als die van een regel, en staat aangevinkt zodra alle
  zichtbare regels dat zijn. In een lijst waarin elke regel bij hetzelfde gesprek hoort — na
  zoeken op één conversatie bijvoorbeeld — hield de app dat vakje voor een regel, en die
  regel noemde geen bericht. Een sleep van twee aangevinkte berichten kwam zo als drie
  regels binnen: twee mails en één die werd geweigerd met "Kon niet zien welk bericht deze
  rij is", terwijl de balk "2 van 3 opgeslagen" meldde. Een vinkje telt nu alleen als regel
  wanneer er een regel om heen staat.

### Changed
- **The label picker shows one mailbox at a time.** Every linked mailbox got a column of its
  own in a 768 px panel, so ten accounts left nine columns of 63 px. A row spends 59 px on
  its checkbox, icon and gaps before the name starts, which left 4 px of label name, heads
  cut to seven characters, and one list as long as the longest mailbox. There is now a 240 px
  rail of mailboxes beside a single full-width label list, each with its own scroll, and the
  open mailbox stays above its labels instead of scrolling away. Every rail row carries what
  a column used to say by being in sight: an amber dot when the scan already found this mail
  there, a blue count of what is ticked, a red dot when the mailbox cannot be read, and while
  a search runs, how many labels it leaves standing — type "fact" and you see which mailboxes
  hold one. The footer names the ticked label per mailbox, because with a rail there is
  always a mailbox out of sight.

### Fixed
- **Two dragged mails are no longer three.** Gmail's own select-all in the toolbar is the
  same kind of checkbox as a row's and is ticked as soon as every visible row is. In a list
  where every row belongs to one conversation — after searching for that conversation, say —
  the app took that box for a row, and that row named no message. A drag of two ticked
  messages arrived as three rows: two mails and one refused with "Kon niet zien welk bericht
  deze rij is", while the strip read "2 van 3 opgeslagen". A tick now counts as a row only
  when a row encloses it.

### Voor ontwikkelaars
- **De fantoomrij is in de DOM gemeten, niet beredeneerd.** De console gaf voor twee
  aangevinkte mails drie treffers op `[role="checkbox"][aria-checked="true"]`, waarvan één
  zonder rij-voorouder. Dat sluit aan op de 26 eerdere sleepacties in `notify.log`: geen
  daarvan had een kale rij, en geen daarvan had een selectie binnen één gesprek — precies de
  voorwaarde die de werkbalk-checkbox nodig heeft om aan een threadId te komen, want
  `threadIdFromDragTarget` haakt alleen af als de zoektocht meer dan één id vindt.
  `selectedRows` slaat zo'n vakje nu over via `insideOneRow`, dat op `role="row"` matcht of
  op een voorouder die zelf het threadId draagt.
- **De rail is afgeleide staat, geen tweede waarheid.** `mailbox-rail.ts` bevat de vier pure
  functies erachter — `mailboxRows`, `pickedChips`, `firstPickable`, `localPart` — met eigen
  tests op de tellers, de zoektreffers en de volgorde van de chips. `mailboxRows` gebruikt
  dezelfde `filterLabels` als de lijst ernaast, zodat het getal in de rail niet uit elkaar
  kan lopen met wat je te zien krijgt.
- **De layout zelf is nog niet in een draaiende installatie bekeken.** De logica eronder is
  getest, de indeling is op maat nagebouwd — maar dat is niet hetzelfde als het ding zien
  werken. Daarom een beta.

## [0.3.1-beta.10] — 2026-08-18

### Toegevoegd
- **Opgeslagen mail wordt na drie dagen weggegooid.** De map waarin een sleep landt was een
  archief dat alleen groeide: er werd nooit iets opgeruimd, terwijl er volledige klantmail
  in staat, buiten Gmail, op een netwerkschijf. De app ruimt nu op bij het opstarten en
  daarna elke zes uur, zodat een computer die een week aan blijft staan niet alleen op de
  dag van opstarten opruimt. De leeftijd komt uit de datum in de mapnaam en niet uit de
  tijd van het bestand zelf, want die is op een omgeleide netwerkschijf niet te vertrouwen.

### Gewijzigd
- **In `log.jsonl` staat niet langer de inhoud van je mail.** Die log hield van elke
  opgeslagen mail de volledige tekst bij — een tweede kopie van elke mail die ooit door de
  app ging, op een schijf waar niemand mail verwacht, en hij bleef staan als de mails zelf
  al lang weg waren. De log houdt nu alleen bij *wat* er met een mail gebeurde: wanneer,
  welk postvak, welk gesprek, afzender, onderwerp en waar hij is neergezet. De tekst die
  eerdere versies er al in schreven wordt bij elke opruimronde uit de bestaande regels
  gehaald, ongeacht hoe oud ze zijn.

### Opgelost
- **Een sleep pakt het bericht dat je aanwijst, of hij zegt dat hij het niet kon.** Twee
  wegen leverden stil een mail op die je niet had aangewezen. Vinkte je drie berichten van
  hetzelfde gesprek aan, dan kon Gmail bij één van die regels niet zeggen welk bericht het
  was; daar sloeg de app dan het nieuwste bericht van dat gesprek op — een mail die een
  andere regel van diezelfde sleep al had opgeslagen. Zo werden drie aangevinkte mails er
  twee, met een dubbele. En sleepte je een ouder bericht uit een lang gesprek in een
  postvak zonder koppeling, dan kon dat bericht helemaal niet opgehaald worden en ging
  ook daar het nieuwste mee. Dat bericht wordt nu bij naam opgevraagd, en lukt het dan nog
  niet, dan meldt de balk "2 van 3 opgeslagen" in plaats van je een verkeerde mail te geven.

### Added
- **Saved mail is thrown away after three days.** The folder a drag lands in was an archive
  that only ever grew: nothing was ever removed, while it holds complete customer mail
  outside Gmail on a network share. The app now sweeps at startup and every six hours after,
  so a machine that stays on for a week does not only clean up on the day it was started.
  Age comes from the date in the folder name rather than the file's own timestamp, which on
  a redirected share is not to be trusted.

### Changed
- **`log.jsonl` no longer holds the content of your mail.** That log kept the full text of
  every mail saved — a second copy of every mail that ever passed through the app, on a
  share where nobody expects mail to be, still there long after the mails themselves were
  gone. It now records only *what* happened to a mail: when, which mailbox, which
  conversation, sender, subject and where it was put. Text that earlier versions already
  wrote is taken out of the existing lines on every sweep, however old they are.

### Fixed
- **A drag takes the message you point at, or says it could not.** Two routes silently
  handed over a mail you had not pointed at. With three messages of one conversation ticked,
  Gmail could not say which message one of those rows was, and the app saved that
  conversation's newest message for it — a mail another row of the same drag had already
  saved. Three ticked mails became two, with a duplicate. And dragging an older message out
  of a long conversation in a mailbox without a link, that message could not be fetched at
  all and the newest went along there too. That message is now asked for by name, and if it
  still cannot be found the strip reads "2 van 3 opgeslagen" instead of giving you the
  wrong mail.

### Voor ontwikkelaars
- **Beide sleepfouten zijn op productielogs gemeten, niet beredeneerd.** De eerste stond in
  een log als drie rijen van één gesprek waarvan de middelste geen `|msg-f:` in
  `data-thread-id` had; `itemsForDrag` markeert zo'n rij nu (`messageUnknown`) en
  `saveOneThread` weigert hem vóór het ophalen. Waaróm Gmail die rij zo rendert is nog niet
  gemeten — dit voorkomt de verkeerde mail, het haalt de goede nog niet op. De tweede stond
  er twee keer als `gesleept bericht niet in de conversatie gevonden`: de pagina-route
  refereert een ingeklapt gesprek niet volledig, dus `permMsgIdsToFetch` zet de id die de
  sleep draagt vooraan de lijst met op te halen berichtpagina's.
- **De logregels zeggen nu genoeg om dit zonder DOM-meting te lezen.** Een onleesbare rij
  krijgt `|?` in de `[drag]`-regel, en de terugval noemt het bericht dat hij koos — zonder
  dat laatste is uit een log niet te zien of twee rijen op dezelfde mail landden.
- **Het opruimen is twee pure functies plus één die schrijft.** `expiredEntries` en
  `logLinesWithoutBody` zijn getest op de termijngrens, op stempel-boven-mtime en op een
  regel die niet te parsen valt; `cleanMailDrop` draait in de tests tegen een echte
  tijdelijke map, omdat het de enige functie in de app is die iets verwijdert. `log.jsonl`
  wordt via een tijdelijk bestand en een rename herschreven, zodat een halve schrijfactie
  de log laat staan zoals hij was.

## [0.3.1-beta.9] — 2026-08-17

### Gewijzigd
- **Aan de app verandert in deze versie niets; er is alleen code weg die al niets meer
  deed.** Bijna 500 regels: een venster dat nog "Test" toonde en nooit werd geopend, twee
  hulpfuncties die overbleven toen de Outlook-sneltoetsen eruit gingen, dubbele varianten
  van code die elders al in een betere vorm stond, een kanaal tussen de twee helften van
  de app dat niemand ooit gebruikte, en zes teksten die nergens meer op het scherm komen.
  De tests draaien alle 1372 nog.

### Changed
- **Nothing about the app changes in this version; only code that had stopped doing
  anything is gone.** Close to 500 lines: a window that still read "Test" and was never
  opened, two helpers left behind when the Outlook shortcuts went, duplicate versions of
  code that already stood elsewhere in a better shape, a channel between the app's two
  halves that nobody ever sent on, and six strings that no longer reach the screen. All
  1372 tests still run.

### Voor ontwikkelaars
- **De hele boom is één keer nagelopen op dode einden.** Niet op gevoel: een importgraaf
  over alle 279 bestanden, `tsc` met `--noUnusedLocals --noUnusedParameters` over beide
  tsconfigs, en alle 87 IPC-kanalen, 245 UI-teksten en prefs-keys aan beide kanten
  geteld. Eruit: `src/sanity.ts` met zijn test en de `src`-regel in `tsconfig.json`;
  `electron/gmail/google-apps-open.ts`, een shim die na opruiming één re-export overhield
  terwijl `surface-opener.ts` al rechtstreeks uit `renderer/lib/` importeerde; het
  `SET_SNOOZE`-kanaal met zijn handler, want de tray regelt snooze in main zelf; de
  `labelFromDragTarget` in `dropzone.ts` die stil verloren had van die in
  `label-drop.ts`; en de vlag `ALWAYS_VISIBLE`, die alleen `false` kon zijn.
  Dekking is verhuisd in plaats van geschrapt: de trim-, ellipsis- en leeg-onderwerp-
  gevallen staan nu op `matchThreadsBySubject`, de orde- en dubbelen-gevallen op
  `filterPinned`. De 13 tests die wél verdwenen, hoorden bij weggehaalde code.
- **De avatar was drie keer nagebouwd en is nu één `renderer/app/Avatar.tsx`.**
  Compose-picker, toastkaart en de accountlijst in de instellingen tekenden alle drie
  hetzelfde rondje met dezelfde terugval op de eerste letter. Omdat de lijstversie in een
  `.map()` stond, hield die stukke foto's bij in een map (`brokenAvatars`); nu houdt elke
  avatar zijn eigen vlag bij en is die map weg. Eén verschil is bewust blijven staan: de
  instellingenrij neemt de letter van `p.name`, de compose-picker die van `a.label`.
  Blijven staan: `metadata` in `layout.tsx` (dat leest Next.js zelf), en de ruim honderd
  dingen die `export` zijn maar alleen in hun eigen bestand gebruikt worden.
  De opruiming zelf zit in commit `8e18e9c`.

## [0.3.1-beta.8] — 2026-08-17

### Opgelost
- **Meerdere mails tegelijk slepen pakt nu alle mails die je aanvinkte.** Staat je lijst
  op losse berichten in plaats van gesprekken, dan horen twee aangevinkte regels soms bij
  hetzelfde gesprek. De app hield die twee voor één mail: er verdween er één, en van de
  ander werd het nieuwste bericht van dat gesprek opgeslagen in plaats van de regel die je
  had aangevinkt. Elke aangevinkte regel staat nu voor zijn eigen bericht.
- **Een sleep die niet alles kon opslaan zegt dat nu ook.** Sleepte je drie mails en lukte
  er één niet, dan meldde de balk "2 berichten opgeslagen" — precies de tekst van een
  gelukte sleep. Er staat nu "2 van 3 opgeslagen".
- **Een label slepen haalt het hele label op.** Gmail vult zo'n lijst regel voor regel, en
  de app nam wat er op dat moment stond. Daardoor leverde hetzelfde label de ene keer twee
  mails op en de andere keer één. Er wordt nu gewacht tot de lijst compleet is.

### Fixed
- **Dragging several mails at once now takes every mail you ticked.** When your list shows
  separate messages instead of conversations, two ticked rows can belong to the same
  conversation. The app treated those two as one mail: one disappeared, and for the other
  it saved that conversation's newest message instead of the row you had ticked. Every
  ticked row now stands for its own message.
- **A drag that could not save everything now says so.** Drag three mails and have one
  fail, and the strip reported "2 berichten opgeslagen" — the wording of a drag that
  worked. It now reads "2 van 3 opgeslagen".
- **Dragging a label fetches the whole label.** Gmail fills such a list row by row, and the
  app took whatever stood there at that moment. The same label therefore yielded two mails
  one time and one the next. It now waits until the list is complete.

## [0.3.1-beta.7] — 2026-08-17

### Opgelost
- **De teller in de taakbalk telt geen postvakken meer mee die er niet zijn.** Bij het
  opstarten opent de app kort een venster per Google-account om te zien wie er is
  aangemeld en of er nieuwe delegaties bij zijn gekomen. Leverde zo'n ronde niets op,
  dan werd het venster weggegooid maar bleef het aantal ongelezen mail dat het had
  doorgegeven staan — bij niemand, en dus voor altijd. Elke keer opstarten legde er
  weer een paar bovenop, waardoor de teller te hoog stond en niet meer op nul kwam ook
  al had je alles gelezen. De teller houdt nu alleen de postvakken aan die je echt hebt.
- **De Google-koppeling zit weer in de installer.** Op een verse computer vroeg de app
  om zelf een configuratiebestand te importeren voordat je een account kon koppelen.
  De koppeling hoort standaard mee te komen, en dat doet ze nu weer.

### Fixed
- **The taskbar counter no longer counts mailboxes that are not there.** At startup the
  app briefly opens a window per Google account to see who is signed in and whether new
  delegations have appeared. When such a round came up empty the window was thrown away,
  but the unread count it had reported stayed behind — belonging to nobody, and therefore
  forever. Every startup piled on a few more, leaving the counter too high and unable to
  reach zero even with everything read. The counter now keeps only the mailboxes you
  actually have.
- **The Google link ships in the installer again.** On a fresh machine the app asked you
  to import a configuration file yourself before an account could be linked. That link is
  meant to come along by default, and it does again.

## [0.3.1-beta.5] — 2026-08-17

### Gewijzigd
- **De teller in de taakbalk schrijft op waar hij zijn getal vandaan haalt.** Alleen
  om te kunnen zien waarom hij soms te hoog staat of blijft hangen: bij elke
  verandering komt er een `[badge]`-regel in `notify.log` met per postvak het aantal
  en de bron ervan. Aan de teller zelf verandert niets.

### Changed
- **The taskbar counter records where its number comes from.** Purely to find out why
  it sometimes reads too high or stops moving: every change writes a `[badge]` line to
  `notify.log` naming each mailbox, its count and the source that reported it. The
  counter itself is unchanged.

## [0.3.1-beta.4] — 2026-08-13

### Gewijzigd
- **Alleen @abovomaxlead.nl-accounts worden aan Gmail gekoppeld.** Voeg je een
  privé-account toe, dan komt er geen toestemmingsvenster meer: het postvak staat
  gewoon in de zijbalk en je leest het als altijd, maar de app koppelt het niet aan
  de Gmail-API. Er verschijnt dus ook geen Verbinden-knop en geen melding
  rechtsonder die je vraagt iets te herstellen wat niet gekoppeld hoort te zijn.
  Een koppeling van vóór deze versie voor zo'n account wordt bij het opstarten
  ongedaan gemaakt.
- **"Blijft staan" staat voortaan uit bij elk postvak.** Een melding verdwijnt
  vanzelf na een paar tellen; blijven staan tot je hem wegklikt is iets wat je nu
  per postvak aanzet bij Instellingen → Meldingen. Ook postvakken die de
  schakelaar nooit hebben aangeraakt volgen de nieuwe stand.

### Opgelost
- **De sleepstrip verschijnt niet meer in een geopende mail.** De leesweergave
  hangt al haar berichten onder één conversatie, waardoor een streep tekst
  selecteren al gold als een sleep: de strip klapte uit en je selectie werd
  gewist. Slepen begint weer alleen in de lijst en op een label.
- **Een label slepen pakt nu de hele regel.** De link in de zijbalk zit alleen om
  de naam heen, dus greep je hem net ernaast — op het aantal, op de witruimte —
  dan zag de app geen label en bleef de strip weg; erger nog, de browser begon
  dan zijn eigen sleep van die link, en die slikt de muisbewegingen op waarmee de
  strip verschijnt. Vandaar dat het de eerste keer vaak misging en de tweede keer
  wel lukte. De regel om de link telt nu mee.

### Changed
- **Only @abovomaxlead.nl accounts are linked to Gmail.** Adding a personal
  account no longer brings up a consent screen: the mailbox sits in the sidebar and
  reads as it always did, but the app never links it to the Gmail API. That also
  means no Connect button and no banner in the corner asking you to repair a link
  that was never meant to exist. A link made before this version for such an
  account is undone at startup.
- **"Persist" is off for every mailbox now.** A notification fades on its own
  after a few seconds; staying up until you dismiss it is something you switch on
  per mailbox under Settings → Notifications. Mailboxes that never touched the
  toggle follow the new default too.

### Fixed
- **The drag strip no longer shows up inside an opened mail.** The reading view
  hangs every message under one conversation, so selecting a line of text already
  counted as a drag: the strip appeared and the selection was cleared. Dragging
  starts in the list and on a label again.
- **Dragging a label now takes the whole row.** The link in the sidebar wraps the
  name and nothing else, so grabbing just beside it — on the count, on the empty
  space — found no label and the strip stayed away; worse, the browser then
  started its own drag of that link, which swallows the mouse moves the strip is
  armed by. Hence the first attempt failing and the second one working. The row
  around the link counts now.


## [0.3.1-beta.2] — 2026-08-13

### Opgelost
- **Mail slepen uit een gedelegeerd postvak werkt.** Een sleep uit zo'n postvak
  gaf foutcode 403: de app viel terug op Gmail's eigen pagina, en die is zonder
  het `/d/<token>/`-deel van de url niet te bereiken — precies het deel dat een
  sleep niet meedraagt. De mail komt nu via de API binnen, met het token dat de
  relay voor dat postvak afgeeft. Geldt ook voor een heel label slepen.
- **Het venster na een mislukte sleep vraagt niet meer om een label.** Er is dan
  niets opgeslagen om te kopiëren, dus in plaats van labels waar je niets aan
  hebt staat er nu wat er misging.

### Fixed
- **Dragging mail out of a delegated mailbox works.** Such a drag returned error
  403: the app fell back to Gmail's own page, which cannot be reached without the
  `/d/<token>/` part of the url — exactly the part a drag does not carry. The mail
  now comes in through the API, on the token the relay issues for that mailbox.
  Dragging a whole label out of one is fixed with it.
- **The window after a failed drag no longer asks for a label.** Nothing was
  saved, so there is nothing to copy; it shows what went wrong instead of labels
  that cannot be used.


## [0.3.1-beta.1] — 2026-08-13

### Toegevoegd
- **Meldingen komen van Gmail zelf, en een klik opent de mail waar de melding
  over ging.** Gmail's eigen pagina meldt de nieuwe mail, de app vangt die op en
  vraagt de API welk bericht het was. Daardoor opent een kaartje precies dat
  bericht, in plaats van het nieuwste van de conversatie.
- **Gedelegeerde postvakken worden via de API gevonden** in plaats van uit de
  accountswitcher gelezen. Een postvak dat in Gmail nog één keer aangeklikt moet
  worden zegt dat er zelf bij, en een gedelegeerd postvak kan nu ook een doel zijn
  als je gesleepte mail kopieert.
- **Per account zie je of de Google-koppeling nog klopt.** Bij Instellingen →
  Accounts staat de status per account, met een knop om de koppeling te
  herstellen als er iets aan mankeert.
- **Een verse machine kan koppelen zonder handwerk.** De app heeft een standaard
  OAuth-config aan boord en accepteert daarnaast het bestand dat Google zelf laat
  downloaden — een oudere config wordt nooit over een nieuwere heen gezet.
- **De meldingenstapel heeft een donkere variant** en volgt het thema.
- **Een zoekbalk boven de labels** in het venster na een sleep. Wat je typt
  versmalt de kolom van elk account tegelijk; labels die je al aangevinkt hebt
  blijven staan, wat je ook zoekt.

### Opgelost
- **Een gesleepte conversatie komt aan als één mail** in plaats van als een map
  met een bericht per stuk.
- **Eén bericht slepen levert dat bericht op, niet het nieuwste van het
  gesprek.** Met gesprekweergave uit is elke regel in je lijst één bericht, en
  die sleep je nu ook als zodanig: de oudere staan er als citaat in, de reacties
  die er later op kwamen blijven achter — anders had je die wel gesleept. Sleep
  je een hele conversatie, dan blijft het bij het laatste bericht.
- **Rene-modus zoomt op 170%** in plaats van 200%.
- **Dubbele en verdwenen meldingen.** Gmail's eigen kanaal werd niet meer stil
  gezet, en elk kaartje komt uit één stapel in plaats van uit twee.
- **Een mail die in zijn eigen venster opent laat het hoofdvenster staan** waar
  het stond.
- **Een gedelegeerd postvak zonder opgeslagen url laat de app niet meer
  vastlopen**; hij weigert die weergave en zegt waarom.
- **Vijf defecten die tegen 0.3.0 gemeld waren**, en de gaten die de review over
  de hele branch aan het licht bracht.

### Added
- **Notifications now come from Gmail itself, and a click opens the mail the
  notification was about.** Gmail's own page announces the new mail, the app
  catches it and asks the API which message it was, so a card opens that message
  rather than the newest one in the conversation.
- **Delegated mailboxes are discovered through the API** instead of read out of
  the account switcher. A mailbox that still needs one click in Gmail says so
  itself, and a delegated mailbox can now be a target when copying dragged mail.
- **Each account shows whether its Google connection still holds**, under
  Settings → Accounts, with a button to repair it.
- **A fresh machine can link without hand-editing anything.** The app ships a
  default OAuth config and also accepts the file Google itself hands you — an
  older config is never written over a newer one.
- **The notification stack has a dark variant** and follows the theme.
- **A search box above the labels** in the window a drag opens. What you type
  narrows every account's column at once, and labels you already ticked stay in
  sight whatever you search for.

### Fixed
- **A dragged conversation arrives as one mail** instead of a folder holding one
  message per file.
- **Dragging one message yields that message, not the newest of its thread.**
  With conversation view off every row in the list is a single message, and it
  now travels as one: the older exchange is quoted inside it, the replies that
  came after it stay behind — you would have dragged one of those otherwise.
  Dragging a whole conversation still yields its last message.
- **Rene mode zooms to 170%** instead of 200%.
- **Duplicate and missing notifications.** Gmail's own channel is no longer
  silenced, and every card comes from one stack instead of two.
- **A mail that opens in its own window leaves the main window** where it was.
- **A delegated mailbox with no stored url no longer crashes the app**; it
  refuses that view and says why.
- **Five defects reported against 0.3.0**, plus the gaps the whole-branch review
  turned up.


## [0.3.0] — 2026-08-07

### Toegevoegd
- **Dropzone bovenaan Gmail om mail te bewaren.** Begin je een conversatie uit
  je berichtenlijst te slepen, dan verschijnt er bovenin een balk. Laat je 'm
  daar los, dan slaat de app elk bericht uit die conversatie op als `.eml` —
  het echte origineel, met alle headers — in een eigen mapje per conversatie.
  Heb je meerdere gesprekken aangevinkt, dan gaan ze allemaal mee.
  Daarnaast komt er per bericht een regel in `log.jsonl`: tijdstip, account,
  afzender, ontvangers, onderwerp, datum, bestandspad en de body als platte
  tekst. De balk meldt daarna hoeveel berichten er zijn opgeslagen, of wat er
  misging. De map kies je bij Instellingen → Algemeen; standaard is dat
  `Documenten\Gmail Desktop\Mail`.
- **Een heel label slepen.** Sleep een label uit de linkernavigatie naar de balk,
  dan komt alle mail uit dat label in één map te staan. Het opzoeken gebeurt in
  een verborgen venster, dus je postvak blijft staan waar het stond. Bij meer dan
  200 gesprekken stopt hij, en dat staat dan in het overzicht en in het log —
  niet stil afkappen.
- **Na een sleep verschijnt een venster** met wat er is opgeslagen, over Gmail
  heen zodat je postvak zichtbaar blijft.
- **Ctrl+Shift+I** opent de devtools van het venster waar je in werkt.
- **Gesleepte mail naar een ander account kopiëren.** Na een sleep kies je in het
  venster naar welke labels de mail toe moet, in elk gekoppeld account. Staat een
  bericht daar al, dan wordt er niets geschreven en vraagt de app eerst wat je
  wilt: alleen de nieuwe erbij, alles erbij, of niets. Herkenning gaat op de
  Message-ID uit de header, dus per label — staat een mail al in "Klanten" maar
  nog niet in "Offertes", dan komt hij alleen in die tweede terecht.
- **Meldingen en de ongelezen-teller komen van Gmail zelf** in plaats van uit de
  pagina te worden gelezen. Gmail meldt een wijziging, de app haalt op wat er
  veranderd is en telt de ongelezen gesprekken bij de bron. Dit vraagt eenmalige
  instelling (een eigen relay en een Pub/Sub-topic) en één keer opnieuw
  toestemming geven per account. Accounts waarvoor dat niet is ingesteld — en
  gedelegeerde postvakken, die geen eigen koppeling hebben — werken precies zoals
  eerst.
- **De accountbalk staat nu bovenaan** in plaats van in een kolom links, en is
  tegelijk de bovenrand van het venster. Elk account is een tabblad met zijn naam,
  het aantal ongelezen en een streepje in zijn eigen kleur. Rechtsklik op een
  tabblad voor de agenda en de andere Google-apps van dát account. De "+" staat
  achter het laatste tabblad, het tandwiel rechts.
- **Instellingen opnieuw ingedeeld:** vier onderdelen naast een navigatiekolom in
  plaats van vijf blokken onder elkaar. Welke meldingen je per account wilt staat
  nu bij Meldingen — daar zie je in één tabel welk account waarvoor piept, in
  plaats van vijf schakelaars per account. Accounts gaat over wie er meedoet: de
  naam, de kleur, en weghalen.

- **Elk account laadt zijn postvak bij het opstarten.** Je hoefde de tabbladen
  één voor één aan te klikken voordat de mail er stond. Nu laadt elk account bij
  het opstarten eenmalig zijn postvak op de achtergrond in, buiten beeld, zodat
  een tabblad er meteen staat als je het aanklikt. Daarna mag de weergave weer
  rusten, dus het kost geen geheugen dat de hele dag warm blijft — een tabblad dat
  je na lange tijd aanklikt kan zichzelf nog even bijwerken.
- **Eigen meldingen in plaats van Windows-meldingen.** Meldingen verschijnen nu
  rechtsonder in een eigen venster en stapelen wél: tot vijf kaartjes onder elkaar,
  en komt er een zesde bij, dan maakt de app er één melding van met het totaal
  erop. Ze blijven staan tot je ze wegklikt — dat deed Windows nooit, hoe vaak je
  het ook vroeg. Per account kun je dat uitzetten bij Instellingen → Meldingen;
  die meldingen verdwijnen dan na een paar tellen, en blijven staan zolang je
  muis erop staat. Beweeg je over een mailmelding, dan verschijnen Archiveren en
  Gelezen, zodat je een bericht kunt wegwerken zonder de app te openen.

### Gewijzigd
- **Nieuwe meldingsgeluiden.** De vijf geluidjes die de app zelf in elkaar zette met
  de Web Audio API zijn vervangen door vier echte geluidsbestanden: Melding 1 tot
  Melding 4, met Melding 1 als standaard. Had je Belsignaal, Ping, Arpeggio, Klop of
  Tik gekozen, dan bestaat dat geluid niet meer en valt je melding terug op het
  standaardgeluid — je hoort dus wel iets, maar iets anders dan eerst. Bij
  Instellingen → Meldingen kies je opnieuw, met de knop ernaast om te proefhoren.
- **"Altijd in een nieuw venster" gaat nu voor op een uitgesloten app.** Eerst won
  uitsluiten: een app op die lijst ging naar de browser, ook met nieuw-venster aan.
  Dat maakte de twee instellingen tegenstrijdig — je zette iets aan en de lijst
  eronder bleef doen alsof hij nog iets te zeggen had. Nu bepalen de hoofdschakelaars
  het voor alles, en heeft de uitsluitingslijst alleen iets te zeggen als ze beide uit
  staan. Had je een app uitgesloten én nieuw-venster aan, dan opent die app vanaf nu
  in de app in plaats van in je browser.
- **De instellingen hebben inhoud gekregen, tab voor tab.** Weergave (de getallen
  aan of uit, het tray-icoon, de ondergrens van het venster), Downloads (waar een
  download heen gaat, eerst vragen, map openen — de app handelde downloads tot nu
  toe helemaal niet af), Phishing Protection (de host laten zien voordat een link
  naar de browser gaat — waar de link écht heen gaat, niet de google.com-omleiding
  die Gmail om elke link zet — met een lijst die zichzelf vult als je "altijd goed"
  aanvinkt; over Google's eigen apps vraagt de app nooit, over de rest van
  google.com wel), Bijwerken, Geavanceerd
  (hardwareversnelling), Gmail (mail maken in een eigen venster en dat venster
  sluiten na verzenden), Google Apps (in de app of in de browser, per app een
  uitzondering, de naam en de kleur van het account op een appvenster), en bij
  Meldingen: afzender en onderwerp wel of niet in de melding, geluid, een testknop,
  en wat een klik op een download-melding doet.
- **Accounts is een kaart geworden.** Eén kaart per account met de naam, de pillen
  die zeggen wat je van dat account merkt, de kleuren, een potlood om de naam te
  wijzigen en een prullenbak. Je kan de kaarten slepen om de volgorde te veranderen,
  en de knop "Erbij" staat rechtsboven.
- **Saved Searches en License zijn uit de kolom.**
- **De instellingen zijn opnieuw ingericht.** Een kolom met negentien secties in
  drie groepen — wat je hebt gehaald, de voorkeuren zelf, en wat er over de app te
  lezen valt — naast één wit vlak met de sectie erin. De Bewaren-knop is weg: elke
  instelling legt zichzelf al meteen vast, dus de knop deed niets. Sluiten staat nu
  in de hoek van het vlak, met Esc eronder, en Esc werkt ook echt. De aan/uit-
  vakjes zijn schakelaars geworden.
- **Instellingen staan waar je ze zoekt.** Het thema staat bij Weergave, de map
  voor gesleepte mail bij Downloads, en wat een klik op een melding doet bij
  Meldingen in plaats van bij Algemeen. Bijwerken en "Wat is er nieuw" zijn eigen
  secties in plaats van blokken onder Over — het puntje dat zegt dat er een update
  klaarstaat, staat nu bij Bijwerken.
- **De standaard-mailclient is een schakelaar en geen knop.** Je kan hem nu ook
  weer uitzetten. Daarvoor claimde de app de mailto:-standaard bij elke start
  opnieuw, waardoor uitzetten geen zin had; dat doet hij niet meer. Wie de
  standaard al is blijft het — er wordt bij het opstarten niets weggehaald.
- **Nieuw: geminimaliseerd starten.** Bij Algemeen → Opstarten. De app komt dan op
  in de taakbalk in plaats van in beeld. Staat los van zelf opstarten, dus het
  werkt ook als je hem met de hand start.
- **Blocker en Unified Inbox zijn er weer uit**, nadat ze gebouwd waren: op verzoek
  volledig verwijderd, inclusief voorkeuren, kanalen en tests. Uit de Gmail-tab zijn
  het verbergen van het logo, de afwezigheidsbalk en de opslagknop ook weggehaald.
- **Verification Codes werkt, met één beperking.** De code wordt gelezen via de
  Gmail-API, dus alleen bij accounts die daarvoor gekoppeld zijn. Het naar de
  prullenbak verplaatsen en op gelezen zetten vraagt het recht `gmail.modify`, dat nu
  in de scopes staat — daardoor moet elk account eenmalig opnieuw toestemming geven.

### Opgelost
- **De lijst met uitgesloten Google-apps bleef aanklikbaar terwijl hij niets deed.**
  Beide hoofdschakelaars beslissen het al voor élke app: staat "Open in de app" uit,
  dan gaat alles naar je browser, en staat "Altijd in een nieuw venster" aan, dan
  krijgt alles zijn eigen venster in de app. In beide gevallen verandert het aanvinken
  van een app daar niets aan — dubbel werk dus. Die lijst is nu uitgeschakeld zolang
  één van de twee zo staat, met een regel erbij die zegt welke schakelaar het bepaalt.
  Je vinkjes blijven bewaard en gaan weer meedoen zodra beide schakelaars uit zijn.
- **Mail door deze app laten gaan werkte niet.** De schakelaar bij Instellingen →
  Algemeen kon de standaard helemaal niet zetten, en de app stond niet eens tussen
  de standaard-apps van Windows — daar was hij dus ook niet met de hand te kiezen.
  Windows bepaalt sinds versie 8 zelf welke app een mail-adres opent, en zet daar
  een ondertekend stempel op; geen enkele app kan daar omheen. De app meldt zich nu
  bij het opstarten aan als mailprogramma, zodat hij in de lijst van Windows
  verschijnt, en de schakelaar is een knop geworden die je rechtstreeks naar die
  lijst brengt. Eronder staat wat Windows er op dit moment van gemaakt heeft.
- **Hetzelfde label twee keer slepen lukte niet.** Na de eerste sleep bleef de
  labelnaam geselecteerd, en dan begon Chromium bij de volgende poging zijn eigen
  sleep van die selectie — waardoor de balk nooit verscheen. Alleen bij dat ene
  label, wat het extra verwarrend maakte.
- **Het "+"-menu liet Gmail verdwijnen.** Het menu werd in de app zelf getekend en
  moest daarvoor de mailweergave wegduwen. Het is nu een gewoon menu van Windows,
  dat er bovenop past, dus je postvak blijft staan.
- **Een label slepen duurde minuten.** De app bladerde daarvoor door Gmail's
  lijstweergave; nu vraagt hij het rechtstreeks op, vijf gesprekken tegelijk.

### Voor ontwikkelaars
- **Het commentaar in de code is teruggebracht van ruim 20% van alle regels naar
  3,8%.** De afspraak is nu: bovenaan een bestand staat één blok dat zegt waar het
  bestand voor is en welke valkuil er geldt, en daaronder staat geen enkele losse
  opmerking meer. Wat echt dragend is — Electron staat één webRequest-luisteraar per
  sessie toe, `getStartTime()` is secondes en geen milliseconden, Tailwind 3 heeft
  haakjes nodig bij een fractie-opacity — is naar die kop verhuisd in plaats van
  weggegooid. Alle koppen zijn Engels; `STRINGS_RENE` blijft Nederlands, want dat is
  de taal van de app in de Rene-stand en geen vergeten vertaling.
  Eén ding is er bij verloren: achter elk kanaal in `ipc.ts` stond een korte
  signatuur (`invoke()` met de vorm van het antwoord). Die staat nergens meer.
  De commit `f24dec1` heet "refactor(tests): enhance test descriptions" maar bevat
  in werkelijkheid deze hele opruiming over `electron/`, `renderer/` en `tests/`.
- `npm run dev` start alles met hot reload: wijzigingen in de zijbalk of de modal
  zijn direct zichtbaar, een nieuwe preload herlaadt alleen de Gmail-views, en
  alleen een wijziging in het main-proces herstart de app (automatisch).
- Push vraagt twee regels in `google-oauth.json` (`relayUrl`, `pushTopic`) en de
  relay uit `gmail-push-relay`. Zonder die regels blijft push uit en verandert er
  niets. `GMAIL_PUSH_RELAY_URL` en `GMAIL_PUSH_TOPIC` gaan voor, om tegen een
  lokale relay te testen.

### Added
- **A drop zone at the top of Gmail for keeping mail.** Start dragging a
  conversation out of your message list and a bar appears at the top. Drop it
  there and the app saves every message in that conversation as an `.eml` — the
  real original, headers and all — in its own folder per conversation. If you have
  several conversations ticked, they all come along. Each message also gets a line
  in `log.jsonl`: time, account, sender, recipients, subject, date, file path and
  the body as plain text. The bar then tells you how many messages were saved, or
  what went wrong. You pick the folder under Settings → General; the default is
  `Documents\Gmail Desktop\Mail`.
- **Dragging a whole label.** Drag a label from the left-hand navigation onto the
  bar and all the mail in it lands in one folder. At more than 200 conversations it
  stops, and says so in the summary and the log rather than truncating quietly.
- **After a drop a window appears** showing what was saved, over Gmail so your
  mailbox stays visible.
- **Ctrl+Shift+I** opens the devtools for the window you are working in.
- **Copying dragged mail to another account.** After a drop, pick which labels in
  which connected accounts the mail should go to. If a message is already there,
  nothing is written and the app asks first: add only the new ones, add everything,
  or nothing. Recognition uses the Message-ID from the header, so it works per
  label — if a mail is already in "Clients" but not in "Quotes", it lands only in
  the second.
- **Notifications and the unread count now come from Gmail itself** instead of
  being read off the page. Gmail reports a change, the app fetches what changed and
  counts unread conversations at the source. This needs one-time setup (your own
  relay and a Pub/Sub topic) and one re-authorisation per account. Accounts without
  that setup — and delegated mailboxes, which have no connection of their own —
  work exactly as before.
- **The account bar is now along the top** instead of in a column on the left, and
  doubles as the window's top edge. Each account is a tab with its name, its unread
  count and a line in its own colour. Right-click a tab for that account's calendar
  and other Google apps. The "+" sits after the last tab, the gear on the right.
- **Settings rearranged:** four parts beside a navigation column instead of five
  blocks stacked up. Which notifications you want per account now lives under
  Notifications, where one table shows you which account sounds off for what,
  instead of five switches per account. Accounts is about who takes part: the name,
  the colour, and removing one.

- **Every account loads its mailbox at startup.** You used to have to click the
  tabs one by one before the mail was there. Each account now loads its mailbox
  once at startup, in the background and off screen, so a tab is ready the moment
  you click it. The view is then allowed to rest again, so nothing stays warm all
  day taking up memory — a tab you click after a long while may still bring itself
  up to date.

### Changed
- **The settings tabs got their content, tab by tab.** Appearance (unread counts on
  or off, the tray icon, the window's minimum size), Downloads (where a download
  goes, ask first, open the folder — the app did not handle downloads at all until
  now), Phishing Protection (see the host before a link opens in your browser — where
  the link really goes, not the google.com redirect Gmail wraps around every link —
  with a trusted list that fills itself when you tick "always allow"; Google's own apps
  are never asked about, the rest of google.com is), Updates, Advanced (hardware
  acceleration), Gmail (compose in
  its own window, and closing that window after sending), Google Apps (in the app or
  in the browser, a per-app exception, the account's name and colour on an app
  window), and under Notifications: sender and subject in a notification or not,
  sound, a test button, and what clicking a download notification does.
- **Accounts is a card now.** One card per account with the name, chips saying what
  you notice from that account, the colours, a pencil to rename and a bin to remove.
  Cards can be dragged to reorder, and "Add" sits at the top right.
- **Saved Searches and License are gone from the column.**
- **Settings have been laid out again.** A column of nineteen sections in three
  groups — what you have downloaded, the preferences themselves, and what there is
  to read about the app — beside a single white surface holding the section. The
  Save button is gone: every setting already writes itself the moment you change it,
  so the button did nothing. Closing now sits in the corner of that surface with Esc
  under it, and Esc really does close it. The on/off boxes are switches now.
- **Settings sit where you look for them.** The theme is under Appearance, the
  folder for dragged mail under Downloads, and what a click on a notification does
  under Notifications instead of General. Updates and What's New are their own
  sections rather than blocks under About — the dot that says an update is waiting
  now sits on Updates.
- **The default mail client is a switch, not a button.** You can turn it back off
  now. The app used to reclaim the mailto: default on every start, which made
  turning it off pointless; it no longer does. If you already are the default you
  stay it — nothing is removed at startup.
- **New: launch minimized.** Under General → Startup. The app comes up in the
  taskbar instead of on screen. Independent of launching at login, so it works when
  you start it by hand too.
- **Eleven sections are there but do nothing yet** (Download History, Blocker,
  Gmail, Google Apps, Languages, Phishing Protection, Saved Searches, Unified Inbox,
  Verification Codes, License, Advanced). They say there is nothing to set rather
  than pretending otherwise.

### Fixed
- **Dragging the same label twice did not work.** After the first drag the label's
  name stayed selected, so on the next attempt Chromium started its own drag of
  that selection and the bar never appeared. Only for that one label, which made it
  all the more puzzling.
- **The "+" menu made Gmail disappear.** The menu was drawn inside the app, which
  meant pushing the mail view out of the way first. It is now an ordinary Windows
  menu that sits on top, so your mailbox stays put.
- **Dragging a label took minutes.** The app used to page through Gmail's list
  view; it now asks for the mail directly, five conversations at a time.

## [0.2.9] — 2026-07-29

### Toegevoegd
- **Rechtermuisknop-menu voor kopiëren en plakken.** Selecteer je tekst en klik
  je met de rechtermuisknop, dan krijg je nu een menu met Kopiëren en "Zoek … op
  Google". In een invulveld (bijvoorbeeld het opstelvenster of de zoekbalk van
  Gmail) staan ook Ongedaan maken, Opnieuw, Knippen, Plakken en Plakken zonder
  opmaak. Op een link kun je de koppeling kopiëren of in je browser openen, en op
  een afbeelding kun je de afbeelding of de koppeling ervan kopiëren. Werkt in de
  hele app: de zijbalk, Gmail, Agenda en losse venstertjes.

### Opgelost
- **Een bijlage in een nieuw venster openen verving je postvak.** Koos je bij een
  pdf (of een ander bestand) "openen in een nieuw venster", dan werd de bijlage
  in het bestaande postvak geladen: je inbox verdween en er was geen weg terug.
  Bijlagen openen nu in je standaardbrowser, buiten de app.

### Added
- **Right-click menu for copying and pasting.** Select text and right-click to
  get a menu with Copy and "Search Google for …". In an editable field (Gmail's
  compose window or search box, for instance) it also offers Undo, Redo, Cut,
  Paste and Paste without formatting. On a link you can copy the address or open
  it in your browser, and on an image you can copy the image or its address.
  Works throughout the app: the sidebar, Gmail, Calendar and pop-out windows.

### Fixed
- **Opening an attachment in a new window replaced your mailbox.** Choosing
  "open in a new window" for a PDF (or any other file) loaded the attachment into
  the existing mail view: the inbox disappeared with no way back. Attachments now
  open in your default browser, outside the app.

## [0.2.8] — 2026-07-15

### Toegevoegd
- **Meldingsgeluid per account aan/uit.** In Instellingen → Accounts heeft elke
  postbus nu een "Geluid"-vinkje. Zet je het uit, dan blijven de meldingen van
  die postbus gewoon zichtbaar op je bureaublad, maar zonder geluid. Handig voor
  bijvoorbeeld een gedeelde (gedelegeerde) postbus waarvan je de meldingen wel
  wilt zien maar niet wilt horen. Staat standaard aan, en werkt los van het
  cijfer op de taakbalk en van "Niet storen".

### Added
- **Per-account notification sound on/off.** In Settings → Accounts each mailbox
  now has a "Sound" checkbox. Turn it off and that mailbox's notifications still
  appear on your desktop, just without a sound. Handy for, say, a shared
  (delegated) mailbox whose notifications you want to see but not hear. On by
  default, and independent of the taskbar badge and of Do Not Disturb.

## [0.2.7] — 2026-07-15

### Opgelost
- **Het taakbalk-cijfer bleef hangen.** Het aantal ongelezen berichten op het
  app-icoon bleef soms op een oud getal staan, ook nadat alles gelezen was —
  bijvoorbeeld na het vernieuwen van een gedeelde postbus. Het cijfer klopt nu
  weer en verdwijnt zodra er niets ongelezen is.
- **Inloggen of verifiëren opende geen venster.** In plaats van een
  inlogvenster verscheen soms een Windows-melding ("Download een app om deze
  koppeling te openen"). Het inlogvenster opent nu gewoon, zodat je kunt
  inloggen en verifiëren.

### Fixed
- **The taskbar badge count got stuck.** The unread count on the app icon
  sometimes stayed on an old number even after everything was read — for
  example after a shared mailbox refreshed. The count is now correct again and
  clears as soon as nothing is unread.
- **Logging in or verifying opened no window.** Instead of a login window, a
  Windows dialog sometimes appeared ("Download an app to open this link"). The
  login window now opens as expected, so you can log in and verify.

## [0.2.6] — 2026-07-13

### Opgelost
- **Account verwijderen deed niets.** Klikken op "Weg ermee" bij een account in
  de instellingen had geen effect meer: het account bleef gewoon in de lijst
  staan. Verwijderen werkt nu weer, en het account blijft ook na een
  herdetectie verborgen.

### Fixed
- **Removing an account did nothing.** Clicking "Remove" on an account in
  settings no longer had any effect: the account simply stayed in the list.
  Removal works again, and the account also stays hidden after re-detection.

## [0.2.5] — 2026-07-10

### Opgelost
- **"Volledig bericht weergeven" opende in hetzelfde venster.** Bij een
  ingekort bericht opende de link "Volledig bericht weergeven" de volledige
  tekst in hetzelfde venster, waarna je niet meer terug kon naar je inbox. De
  link opent nu in een apart venster, net als in de browser.

### Fixed
- **"View entire message" opened in the same window.** On a clipped email, the
  "View entire message" link loaded the full text into the same window, leaving
  no way back to your inbox. It now opens in a separate window, as it does in the
  browser.

## [0.2.4] — 2026-07-10

### Toegevoegd
- **Melding bij een nieuwe update.** Zodra er een nieuwe versie klaarstaat, krijg
  je een melding op je bureaublad. Klik erop en de app opent meteen bij de
  update-instellingen, waar je de update kunt downloaden en installeren. De app
  kijkt nu ook elke 30 minuten of er een update is (voorheen alleen bij het
  opstarten).

### Opgelost
- **Achtergebleven getal in de taakbalk.** Had je al je post gelezen, dan bleef
  er soms nog een ongelezen-getal op het app-icoon in de taakbalk staan totdat je
  de app opnieuw opende of er nieuwe post binnenkwam. Het getal verdwijnt nu
  meteen zodra er niets meer ongelezen is.

### Added
- **Update-available notification.** When a new version is ready, you get a
  desktop notification. Click it and the app opens straight to the update
  settings, where you can download and install the update. The app now also
  checks for an update every 30 minutes (previously only at launch).

### Fixed
- **Stale taskbar badge.** After you'd read all your mail, the app icon in the
  taskbar sometimes kept showing an unread number until you reopened the app or
  new mail arrived. The number now clears immediately once nothing is unread.

## [0.2.3] — 2026-07-09

### Toegevoegd
- **Badge-teller per account aan/uit.** In Instellingen → Accounts heeft elk
  account nu een "Badge"-vinkje. Zet je het uit, dan telt de ongelezen post van
  dat account niet meer mee in het getal op het app-icoon in de taakbalk.
  Standaard staat het aan (net als voorheen). Dit verandert alleen het
  taakbalk-getal — meldingen en de teller in de zijbalk blijven gewoon werken.

### Added
- **Per-account taskbar badge toggle.** In Settings → Accounts, each account now
  has a "Badge" checkbox. Turn it off and that account's unread mail no longer
  counts toward the number on the taskbar app icon. Default is on (unchanged
  from before). This only affects the taskbar count — notifications and the
  sidebar unread counter keep working as usual.

## [0.2.2] — 2026-07-09

### Toegevoegd
- **Gedelegeerde postvakken.** Postvakken die een ander account aan jou heeft
  gedelegeerd (Gmails "toegang delegeren") verschijnen nu als eigen account in
  de zijbalk. De app herkent gedelegeerde postvakken waar je al toegang toe hebt
  en stelt ze voor; je kunt ze toevoegen of verwijderen, en ze worden onthouden
  na een herstart. Elk postvak heeft zijn eigen ongelezen-teller en meldingen,
  net als een gewoon account.

### Opgelost
- **Inloggen met een Workspace-account dat via Microsoft gaat, werkt nu.** Gaat
  het inloggen van je Google Workspace-domein via Microsoft (Entra ID /
  Office 365), dan mislukte het toevoegen van het account eerder met de melding
  "AADSTS900561: The endpoint only accepts POST requests". De app stuurde de
  Microsoft-inlogstap naar je browser als het verkeerde soort verzoek; nu blijft
  het inloggen in de app zelf, zodat het gewoon lukt.

### Added
- **Delegated mailboxes.** Mailboxes another account has delegated to you
  (Gmail's "delegate access") now appear in the sidebar as their own account.
  The app detects delegated mailboxes you already have access to and suggests
  them; you can add or remove them, and they're remembered across restarts. Each
  has its own unread badge and notifications, just like a regular account.

### Fixed
- **Signing in with a Microsoft-federated Workspace account now works.** If your
  Google Workspace domain signs in through Microsoft (Entra ID / Office 365),
  adding the account previously failed with "AADSTS900561: The endpoint only
  accepts POST requests". The app was handing the Microsoft sign-in step to your
  browser as the wrong kind of request; it now keeps the sign-in inside the app
  so it completes normally.

## [0.2.1] — 2026-07-08

### Toegevoegd
- **Google-apps per account** — naast Mail en Agenda opent elk account nu ook
  Drive, Documenten, Spreadsheets, Presentaties, Keep, Contacten en Chat in de
  app. Onder de agendaknop zit een nieuw rasterknopje dat de apps van dat
  account uitklapt.
- Links naar deze Google-apps (bijvoorbeeld een Documenten-link in een e-mail)
  openen nu in de app zelf, in het juiste onderdeel, in plaats van in de
  externe browser. De nieuwe onderdelen sturen geen meldingen.

### Added
- **Google apps per account** — next to Mail and Calendar, each account can now
  open Drive, Docs, Sheets, Slides, Keep, Contacts and Chat inside the app. A
  new grid button under the calendar button expands that account's apps.
- Links to these Google apps (e.g. a Docs link in an email) now open inside the
  app, in the right section, instead of in the external browser. The new
  sections don't send notifications.

## [0.2.0] — 2026-07-08

### Added
- **The tray icon's right-click menu can now do more:**
  - **Snooze notifications** — for 10, 30 or 60 minutes, or "until I turn them
    back on". The menu shows when notifications will resume; a timed snooze
    clears itself when it expires, and "Turn notifications on" lifts it
    immediately.
  - **Check for updates** straight from the tray. It brings the window forward,
    opens Settings, and once the check finishes shows a small popup: a newer
    version is available (with a Download button), you're already on the latest
    version, or the check couldn't be completed.
  - **Start at login** — a checkbox kept in sync with the same setting in
    Settings.

### Toegevoegd
- **In het kleine menu (rechtsklik op het plaatje onderin je scherm) kun je nu
  meer doen:**
  - **Even geen piepjes.** Kies 10, 30 of 60 minuten stil, of "totdat ik ze weer
    aanzet". Het menu laat zien tot hoe laat het stil blijft. Is de tijd om? Dan
    komen de piepjes vanzelf weer terug. Wil je ze eerder terug? Klik op "Piepjes
    weer aan".
  - **Kijken of er iets nieuws is.** De app kijkt of er een nieuwere versie is.
    Het venster komt naar voren en de instellingen gaan open. Is er iets nieuws?
    Dan kun je op de knop klikken om het op te halen. Is alles al goed? Dan zegt
    de app dat. Lukt het kijken niet? Dan zegt de app dat ook.
  - **Vanzelf opstarten.** Zet dit vinkje aan. Dan gaat de app vanzelf aan als je
    de computer aanzet.

## [0.1.9] — 2026-07-08

### Opgelost
- Herinneringen uit Google Agenda komen nu ook echt binnen als melding op je
  computer. Eerst stuurde de agenda die herinneringen op een manier weg die de
  app niet kon laten zien, dus zag je ze niet. Nu laat de app ze wel zien. Ze
  luisteren netjes naar je instellingen: staat "niet storen" of de stille uren
  aan, of heb je agenda-meldingen voor dat account uitgezet, dan blijft het
  stil. Klik je op zo'n herinnering, dan gaat de agenda van dat account open.

### Fixed
- Google Calendar reminders now actually show up as desktop notifications.
  Previously the calendar sent them in a way the app could not display, so you
  never saw them. They now respect your settings: if Do Not Disturb or quiet
  hours are on, or you have turned off Calendar notifications for that account,
  they stay silent. Clicking a reminder opens that account's calendar.

## [0.1.8] — 2026-07-08

### Added
- Choose how clicking a notification opens its message or event: **in the app**
  (default — brings the window forward and opens it in place) or **in a new
  window**. Setting lives under General.
- Settings now has a **Save** button and a "Saved ✓" confirmation. All controls
  still apply instantly; Save additionally commits an in-progress name edit and
  confirms everything was stored.

### Fixed
- Clicking a notification while the app is minimized now restores and focuses
  the window (with "Open in the app"), instead of leaving it minimized behind a
  stray window.
- Clicking a notification no longer opens **two** windows in "Open in a new
  window" mode (the app's own open and Gmail's follow-up popup both fired).
- Account name edits now also save on Enter, and the quiet-hours time fields no
  longer lose their value while you're typing a new time.
- **Clicking a mail notification now opens the clicked message**, not just the
  account's inbox. The "When you click a notification" setting now works as
  intended: *in the app* opens the message in place, *in a new window* opens it
  in Gmail's focused pop-out reading window (just the message, without the
  sidebar/search chrome). (Gmail's notifications carry no message reference and
  its own click handler does nothing inside the wrapper, so the app resolves the
  message from the notification's subject and triggers Gmail's own pop-out; if
  that button can't be found it falls back to a full thread window.)
- The app no longer crashes ("Cannot read properties of undefined") after a
  Google page inside a view closes itself, e.g. Gmail's pop-out compose after
  sending. Dead views are now cleaned up.
- Fixed a crash on quit ("Object has been destroyed") when views were torn down
  after the main window had already closed.
- Fixed a crash ("Object has been destroyed") when clicking a notification after
  the main window had been closed/torn down — the click now rebuilds the window
  and brings the app back instead of failing silently.
- Clicking a notification no longer triggers Gmail's "pop-up blocked" warning
  (the app opens the message itself and hands Gmail's follow-up popup a
  harmless stub instead of a blocked-looking null window).

## [0.1.7] — 2026-07-07

### Fixed
- Links clicked inside an email now open in your default browser instead of
  loading inside the mail view. Gmail, Calendar and Google sign-in navigation
  still stay in the app.

## [0.1.6] — 2026-07-07

### Fixed
- Per-account notification toggles in Settings now reflect the stored state and
  respond to clicks. Previously a toggle could show "on" while notifications for
  that account were actually muted, and toggling it had no effect (the settings
  UI was not kept in sync after a change).

### Added
- **Calendar reminders.** Google Calendar's own event reminders can now appear as
  desktop notifications, enabled per account (opt-in). They respect the global
  Do Not Disturb switch and quiet hours, and clicking a reminder opens that
  account's calendar. No calendar data is read — Google Calendar fires the
  reminders itself from a background view.
- Each account row in Settings now has separate **Mail** and **Calendar**
  notification toggles.

## [0.1.5] — 2026-07-06

### Added
- Launch at login (optional) and remembered window size/position.
- Per-account notifications with a global Do Not Disturb switch and quiet hours.
- Clicking a notification restores the window and switches to the right account.
- Drag to reorder accounts in the sidebar, and custom per-account labels.
- Keyboard shortcuts: Ctrl+1–9 to switch accounts, Ctrl+N to compose.
- Per-account zoom (Ctrl +/−/0), remembered across sessions.
- Light and dark theme for the app shell, following the system with a manual
  override.
- Google Calendar logo for the calendar button; removed the dark frame around
  the Gmail view.

## [0.1.1] – [0.1.4]

Initial Gmail Desktop wrapper: multi-account sidebar with avatars and unread
badges, per-account calendar, desktop notifications, tray with minimize-to-tray,
single-instance, account add/remove, and auto-update from GitHub Releases.
